//! Deterministic grids: every point is checked against an exact reference.
//!
//! This file: the saturating forms on the four types, over the values around
//! zero, around one and at the two ends, in every rounding mode.

#[path = "common/big.rs"]
mod big;
#[path = "common/grid.rs"]
mod grid;
use grid::{MODES, rnd};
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

/// The forms that keep `None` for an operation with no value at all.
macro_rules! saturating_domain_grid {
    ($name:ident, $ty:ident, $int:ty, $n:literal, $scale:expr) => {
        #[test]
        fn $name() {
            type X = $ty<$n>;
            const LO: i128 = <$int>::MIN as i128;
            const HI: i128 = <$int>::MAX as i128;
            let scale: i128 = $scale;
            let mut raws: Vec<$int> = Vec::new();
            for centre in [
                0,
                scale,
                -scale,
                2 * scale,
                -2 * scale,
                3 * scale,
                -3 * scale,
                HI / 2,
                LO / 2,
            ] {
                for d in -2..=2 {
                    raws.push((centre + d).clamp(LO, HI) as $int);
                }
            }
            for d in 0..=2 {
                raws.push((HI - d) as $int);
                raws.push((LO + d) as $int);
            }
            let x = X::from_raw;
            let bound = |negative: bool| if negative { X::MIN } else { X::MAX };

            for &a in &raws {
                for &b in &raws {
                    let want = (b != 0).then(|| (a as i128).div_euclid(b as i128).clamp(LO, HI));
                    assert_eq!(
                        x(a).saturating_div_euclid(x(b)).map(|q| q as i128),
                        want,
                        "div_euclid {a} {b}"
                    );
                }
                for m in MODES {
                    let want = (a != 0).then(|| rnd(scale * scale, a as i128, m).clamp(LO, HI));
                    assert_eq!(
                        x(a).saturating_recip(m).map(|v| v.raw() as i128),
                        want,
                        "recip {a} {m:?}"
                    );
                    for &k in &raws {
                        let want = (k != 0).then(|| rnd(a as i128, k as i128, m).clamp(LO, HI));
                        assert_eq!(
                            x(a).saturating_div_int(k, m).map(|v| v.raw() as i128),
                            want,
                            "div_int {a} {k} {m:?}"
                        );
                        // Two equal terms. Only `MIN * MIN` twice leaves the 128 bits
                        // of the reference, upwards.
                        let want = match (a as i128 * k as i128).checked_mul(2) {
                            Some(total) => rnd(total, scale, m).clamp(LO, HI),
                            None => HI,
                        };
                        assert_eq!(
                            X::saturating_dot(&[x(a), x(k)], &[x(k), x(a)], m)
                                .map(|v| v.raw() as i128),
                            Some(want),
                            "dot {a} {k} {m:?}"
                        );
                        assert_eq!(X::saturating_dot(&[x(a)], &[x(k), x(a)], m), None);
                    }
                    for (name, sat, checked) in [
                        ("ln", x(a).saturating_ln(m), x(a).checked_ln(m)),
                        ("log2", x(a).saturating_log2(m), x(a).checked_log2(m)),
                        ("log10", x(a).saturating_log10(m), x(a).checked_log10(m)),
                    ] {
                        if a <= 0 {
                            assert_eq!(sat, None, "{name} {a} {m:?}");
                        } else if checked.is_some() {
                            assert_eq!(sat, checked, "{name} {a} {m:?}");
                        } else {
                            assert!((a as i128) < scale, "{name} {a} {m:?}");
                            assert_eq!(sat, Some(X::MIN), "{name} {a} {m:?}");
                        }
                    }
                    for n in [-3, -2, -1, 0, 1, 2, 3, 30, 31, -31] {
                        let sat = x(a).saturating_powi(n, m);
                        let checked = x(a).checked_powi(n, m);
                        if a == 0 && n < 0 {
                            assert_eq!(sat, None, "powi {a} {n} {m:?}");
                        } else if checked.is_some() {
                            assert_eq!(sat, checked, "powi {a} {n} {m:?}");
                        } else {
                            assert_eq!(sat, Some(bound(a < 0 && n % 2 != 0)), "powi {a} {n} {m:?}");
                        }
                        if let Some(e) = X::checked_from_int(n as $int) {
                            assert_eq!(x(a).saturating_pow(e, m), sat, "pow {a} {n} {m:?}");
                        }
                    }
                    for &e in &raws {
                        let sat = x(a).saturating_pow(x(e), m);
                        let checked = x(a).checked_pow(x(e), m);
                        let whole = e as i128 % scale == 0;
                        if (a == 0 && e < 0) || (a < 0 && !whole) {
                            assert_eq!(sat, None, "pow {a} {e} {m:?}");
                        } else if checked.is_some() {
                            assert_eq!(sat, checked, "pow {a} {e} {m:?}");
                        } else {
                            let odd = (e as i128 / scale) % 2 != 0;
                            assert_eq!(sat, Some(bound(a < 0 && odd)), "pow {a} {e} {m:?}");
                        }
                    }
                }
            }
            // A total of products outside 128 bits is clamped on its side.
            let m = MODES[0];
            assert_eq!(
                X::saturating_dot(&[X::MIN; 5], &[X::MIN; 5], m),
                Some(X::MAX)
            );
            assert_eq!(
                X::saturating_dot(&[X::MIN; 5], &[X::MAX; 5], m),
                Some(X::MIN)
            );
            assert_eq!(X::saturating_dot(&[], &[], m), Some(X::ZERO));
        }
    };
}

saturating_domain_grid!(fx32_16_domain, Fx32, i32, 16, 1i128 << 16);
saturating_domain_grid!(fx32_0_domain, Fx32, i32, 0, 1i128);
saturating_domain_grid!(fx32_30_domain, Fx32, i32, 30, 1i128 << 30);
saturating_domain_grid!(dec32_4_domain, Dec32, i32, 4, 10i128.pow(4));
saturating_domain_grid!(dec32_0_domain, Dec32, i32, 0, 1i128);
saturating_domain_grid!(dec32_9_domain, Dec32, i32, 9, 10i128.pow(9));
saturating_domain_grid!(fx64_16_domain, Fx64, i64, 16, 1i128 << 16);
saturating_domain_grid!(fx64_0_domain, Fx64, i64, 0, 1i128);
saturating_domain_grid!(fx64_62_domain, Fx64, i64, 62, 1i128 << 62);
saturating_domain_grid!(dec64_4_domain, Dec64, i64, 4, 10i128.pow(4));
saturating_domain_grid!(dec64_0_domain, Dec64, i64, 0, 1i128);
saturating_domain_grid!(dec64_18_domain, Dec64, i64, 18, 10i128.pow(18));

/// The angle of a point, over the axes, the diagonals and the ends. `Dec64`
/// has none of this form: every angle fits each of its formats.
macro_rules! saturating_atan2_grid {
    ($name:ident, $ty:ident, $int:ty, $n:literal, $overflows:literal) => {
        #[test]
        fn $name() {
            type X = $ty<$n>;
            let raws: [$int; 9] = [
                <$int>::MIN,
                <$int>::MIN + 1,
                -2,
                -1,
                0,
                1,
                2,
                <$int>::MAX - 1,
                <$int>::MAX,
            ];
            let mut clamped = 0;
            for y in raws {
                for x in raws {
                    for m in MODES {
                        let (vy, vx) = (X::from_raw(y), X::from_raw(x));
                        let sat = vy.saturating_atan2(vx, m);
                        let checked = vy.checked_atan2(vx, m);
                        if y == 0 && x == 0 {
                            assert_eq!(sat, None);
                        } else if checked.is_some() {
                            assert_eq!(sat, checked, "atan2 {y} {x} {m:?}");
                        } else {
                            assert!(y != 0 || x < 0, "atan2 {y} {x} {m:?}");
                            assert_eq!(
                                sat,
                                Some(if y < 0 { X::MIN } else { X::MAX }),
                                "atan2 {y} {x} {m:?}"
                            );
                            clamped += 1;
                        }
                    }
                }
            }
            // Only a format whose range ends below pi has an angle to clamp.
            assert_eq!(clamped > 0, $overflows);
        }
    };
}

saturating_atan2_grid!(fx32_16_atan2, Fx32, i32, 16, false);
saturating_atan2_grid!(fx32_30_atan2, Fx32, i32, 30, true);
saturating_atan2_grid!(dec32_4_atan2, Dec32, i32, 4, false);
saturating_atan2_grid!(dec32_9_atan2, Dec32, i32, 9, true);
saturating_atan2_grid!(fx64_16_atan2, Fx64, i64, 16, false);
saturating_atan2_grid!(fx64_62_atan2, Fx64, i64, 62, true);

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

/// The product and the quotient of two decimals into a third format, over
/// the edge values of every listed triple of formats.
macro_rules! dec32_to_grid {
    ($name:ident, $d:literal, $d2:literal, $out:literal) => {
        #[test]
        fn $name() {
            const LO: i128 = i32::MIN as i128;
            const HI: i128 = i32::MAX as i128;
            let mut raws: Vec<i32> = vec![i32::MIN, i32::MIN + 1, i32::MAX - 1, i32::MAX];
            for centre in [
                0i64,
                10i64.pow($d),
                -(10i64.pow($d2)),
                46_341,
                -46_341,
                1 << 30,
            ] {
                for d in -1..=1 {
                    raws.push((centre + d) as i32);
                }
            }
            for &a in &raws {
                for &b in &raws {
                    for m in MODES {
                        let (x, y) = (Dec32::<$d>::from_raw(a), Dec32::<$d2>::from_raw(b));
                        let product: Dec32<$out> = x.saturating_mul_to(y, m);
                        let exact = rnd(
                            a as i128 * b as i128 * 10i128.pow($out),
                            10i128.pow($d + $d2),
                            m,
                        );
                        assert_eq!(
                            product.raw() as i128,
                            exact.clamp(LO, HI),
                            "mul_to {a} {b} {m:?}"
                        );
                        let quotient: Option<Dec32<$out>> = x.saturating_div_to(y, m);
                        let want = (b != 0).then(|| {
                            rnd(
                                a as i128 * 10i128.pow($out + $d2),
                                b as i128 * 10i128.pow($d),
                                m,
                            )
                            .clamp(LO, HI)
                        });
                        assert_eq!(
                            quotient.map(|v| v.raw() as i128),
                            want,
                            "div_to {a} {b} {m:?}"
                        );
                    }
                }
            }
        }
    };
}

dec32_to_grid!(dec32_to_2_3_2, 2, 3, 2);
dec32_to_grid!(dec32_to_0_0_9, 0, 0, 9);
dec32_to_grid!(dec32_to_9_9_0, 9, 9, 0);
dec32_to_grid!(dec32_to_9_0_0, 9, 0, 0);
dec32_to_grid!(dec32_to_0_9_9, 0, 9, 9);
dec32_to_grid!(dec32_to_4_4_4, 4, 4, 4);
dec32_to_grid!(dec32_to_2_3_0, 2, 3, 0);
dec32_to_grid!(dec32_to_9_2_3, 9, 2, 3);

/// The quotient in one format, at every scale: the one into the same format.
#[test]
fn dec32_div() {
    fn at<const D: u32>() {
        let raws = [i32::MIN, -7, -1, 0, 1, 3, 10i32.pow(D), i32::MAX];
        for a in raws {
            for b in raws {
                for m in MODES {
                    let (x, y) = (Dec32::<D>::from_raw(a), Dec32::<D>::from_raw(b));
                    let want = (b != 0).then(|| {
                        rnd(a as i128 * 10i128.pow(D), b as i128, m)
                            .clamp(i32::MIN as i128, i32::MAX as i128)
                    });
                    assert_eq!(
                        x.saturating_div(y, m).map(|v| v.raw() as i128),
                        want,
                        "div {a} {b} {m:?}"
                    );
                }
            }
        }
    }
    at::<0>();
    at::<2>();
    at::<9>();
}

/// The table lookup held at its ends, over a table that reaches both ends
/// of the type and one of a single point.
macro_rules! saturating_interp_grid {
    ($name:ident, $ty:ident, $int:ty) => {
        #[test]
        fn $name() {
            type X = $ty<3>;
            type Y = $ty<5>;
            let x = X::from_raw;
            let ys = [
                Y::from_raw(-40),
                Y::from_raw(10),
                Y::from_raw(<$int>::MAX),
                Y::from_raw(<$int>::MIN),
            ];
            let tables: [&[$int]; 4] = [
                &[-100, 0, 50, 1000],
                &[<$int>::MIN, -1, 0, <$int>::MAX],
                &[7],
                &[],
            ];
            for table in tables {
                let xs: Vec<X> = table.iter().map(|&r| x(r)).collect();
                let ys = &ys[..xs.len()];
                let mut probes: Vec<$int> = vec![
                    <$int>::MIN,
                    <$int>::MIN + 1,
                    -101,
                    -1,
                    0,
                    1,
                    7,
                    8,
                    999,
                    1001,
                    <$int>::MAX,
                ];
                probes.extend(table.iter().copied());
                for p in probes {
                    for m in MODES {
                        let got = x(p).saturating_interp(&xs, ys, m);
                        match (table.first(), table.last()) {
                            (Some(&first), _) if p < first => {
                                assert_eq!(got, Some(ys[0]), "{table:?} {p}")
                            }
                            (_, Some(&last)) if p > last => {
                                assert_eq!(got, ys.last().copied(), "{table:?} {p}")
                            }
                            (Some(_), Some(_)) => {
                                assert!(got.is_some(), "{table:?} {p}");
                                assert_eq!(got, x(p).checked_interp(&xs, ys, m), "{table:?} {p}");
                            }
                            _ => assert_eq!(got, None),
                        }
                        if !ys.is_empty() {
                            assert_eq!(x(p).saturating_interp(&xs, &ys[1..], m), None);
                        }
                    }
                }
            }
        }
    };
}

saturating_interp_grid!(fx32_interp, Fx32, i32);
saturating_interp_grid!(dec32_interp, Dec32, i32);
saturating_interp_grid!(fx64_interp, Fx64, i64);
saturating_interp_grid!(dec64_interp, Dec64, i64);
