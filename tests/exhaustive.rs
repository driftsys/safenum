//! Full enumeration on small ranges: validates the algorithm, including
//! every sign combination and every tie, before trusting it on 64 bits.

mod common;
use common::big::{Base, exp_ref, log_ref};
use common::faithful::{
    check_atan2, check_atan2_wide, check_exp_wide, check_faithful, check_faithful_signed,
    check_faithful_wide, check_trig, check_trig_wide, exp_window, exp_window_wide, log_eta,
    log_eta_wide, pow_spec, pow_spec_wide, powi_spec, powi_spec_wide,
};
use common::{
    MODES, display_ref, exact_round, fit, fx32_parse_ref, fx64_parse_ref, is_rounded_quotient,
    is_rounded_quotient_wide, is_rounded_sqrt, parse_ref, sat,
};
use safenum::{
    Dec32, Dec64, Fx32, Fx64, Integrator, Integrator64, Linear, Linear64, LowPass, LowPass64,
    MovingAverage, MovingAverage64, Signal, SignalDef, SignalDef64, div_round,
};

/// The whole 8-bit operand space, and every 16-bit dividend against every
/// 8-bit divisor: the algorithm is enumerated in full on small widths. (The
/// kernel itself is 64-bit only; its behaviour at the edges of i64 is
/// covered by `div_round_extremes`, the unit tests and the Kani harness
/// `div_round_total`.)
#[test]
fn div_round_small_widths() {
    for n in i16::MIN as i64..=i16::MAX as i64 {
        for d in i8::MIN as i64..=i8::MAX as i64 {
            for mode in MODES {
                let got = div_round(n, d, mode);
                if d == 0 {
                    assert_eq!(got, None);
                } else {
                    let q = got.expect("non-zero divisor");
                    assert!(
                        is_rounded_quotient(n as i128, d as i128, mode, q as i128),
                        "div_round({n}, {d}, {mode:?}) = {q}"
                    );
                }
            }
        }
    }
}

#[test]
fn div_round_extremes() {
    for mode in MODES {
        assert_eq!(div_round(1, 0, mode), None);
        assert_eq!(div_round(i64::MIN, -1, mode), None);
        assert_eq!(div_round(0, i64::MIN, mode), Some(0));
        assert_eq!(div_round(i64::MIN, 1, mode), Some(i64::MIN));
        assert_eq!(div_round(i64::MAX, 1, mode), Some(i64::MAX));
        for (n, d) in [
            (i64::MAX, 2),
            (i64::MIN, 2),
            (i64::MAX, i64::MAX),
            (i64::MIN, i64::MAX),
            (i64::MAX - 1, i64::MAX),
            (i64::MIN, -2),
            (i64::MIN, i64::MIN),
            (i64::MAX, i64::MIN),
            (1, i64::MIN),
            (-1, i64::MIN),
            (1 << 62, i64::MIN),
            (i64::MAX, -1),
            (i64::MIN + 1, -1),
            (i64::MIN, -i64::MAX),
        ] {
            let q = div_round(n, d, mode).expect("defined");
            assert!(
                is_rounded_quotient(n as i128, d as i128, mode, q as i128),
                "{n}/{d} {mode:?} = {q}"
            );
        }
    }
}

/// Dec32<2> -> Fx32<24> -> Dec32<2> over the whole non-saturating range of
/// Q8.24 (|value| < 128) and all thirty-six pairs of modes: the identity
/// whenever the way back rounds to nearest, and never more than one step
/// off otherwise.
#[test]
fn dec2_fx24_roundtrip() {
    use safenum::Rounding::{NearestTiesAway, NearestTiesEven, NearestTiesUp};
    for raw in -12_800i32..=12_799 {
        for there in MODES {
            for back in MODES {
                let fx: Fx32<24> = Dec32::<2>::from_raw(raw).saturating_to_fx(there);
                let got: Dec32<2> = fx.saturating_to_dec(back);
                if matches!(back, NearestTiesAway | NearestTiesEven | NearestTiesUp) {
                    assert_eq!(got.raw(), raw, "{there:?} then {back:?}");
                } else {
                    assert!(
                        (got.raw() - raw).abs() <= 1,
                        "{raw}: {there:?} then {back:?}"
                    );
                }
            }
        }
    }
}

/// Every Dec32<1> in a 16-bit window against the oracle, all modes.
#[test]
fn dec1_to_fx8_window() {
    for raw in i16::MIN as i32..=i16::MAX as i32 {
        for mode in MODES {
            let got: Fx32<8> = Dec32::<1>::from_raw(raw).saturating_to_fx(mode);
            let want = sat(exact_round((raw as i128) << 8, 10, mode));
            assert_eq!(got.raw() as i128, want);
            let checked: Option<Fx32<8>> = Dec32::<1>::from_raw(raw).checked_to_fx(mode);
            assert_eq!(checked.map(|v| v.raw() as i128), Some(want));
        }
    }
}

/// Every Fx32<4> pair in a 9-bit window: multiply and divide against the
/// oracle, all modes.
#[test]
fn fx4_mul_div_window() {
    for a in -256i32..=255 {
        for b in -256i32..=255 {
            for mode in MODES {
                let (x, y) = (Fx32::<4>::from_raw(a), Fx32::<4>::from_raw(b));
                let want = exact_round((a as i128) * (b as i128), 16, mode);
                assert_eq!(x.saturating_mul(y, mode).raw() as i128, want);
                assert_eq!(x.checked_mul(y, mode).map(|v| v.raw() as i128), Some(want));
                let got = x.checked_div(y, mode).map(|v| v.raw() as i128);
                if b == 0 {
                    assert_eq!(got, None);
                } else {
                    assert_eq!(got, Some(exact_round((a as i128) << 4, b as i128, mode)));
                }
                // Mixed formats: Fx32<4> / Fx32<2> -> Fx32<6> and -> Fx32<0>.
                let z = Fx32::<2>::from_raw(b);
                let up: Option<Fx32<6>> = x.checked_div_to(z, mode);
                let down: Option<Fx32<0>> = x.checked_div_to(z, mode);
                if b == 0 {
                    assert_eq!((up, down), (None, None));
                } else {
                    let (n, d) = (a as i128, b as i128);
                    assert_eq!(
                        up.map(|v| v.raw() as i128),
                        fit(exact_round(n << 4, d, mode))
                    );
                    assert_eq!(
                        down.map(|v| v.raw() as i128),
                        fit(exact_round(n, d << 2, mode))
                    );
                }
                // Clamped: every quotient of the window is in range, so the
                // same values.
                let same: Option<Fx32<6>> = x.saturating_div_to(z, mode);
                assert_eq!(same, up);
                assert_eq!(x.saturating_div(y, mode), x.checked_div(y, mode));
                let narrow: Fx32<0> = x.saturating_mul_to(z, mode);
                assert_eq!(
                    narrow.raw() as i128,
                    exact_round((a as i128) * (b as i128), 64, mode)
                );
                assert_eq!(
                    x.checked_div_int(b, mode).map(|v| v.raw() as i128),
                    (b != 0).then(|| exact_round(a as i128, b as i128, mode))
                );
            }
        }
    }
}

/// Every 16-bit value: binary round_to_int, rescale down and to_dec.
#[test]
fn fx8_rounding_window() {
    for raw in i16::MIN as i32..=i16::MAX as i32 {
        for mode in MODES {
            let x = Fx32::<8>::from_raw(raw);
            assert_eq!(
                x.round_to_int(mode) as i128,
                exact_round(raw as i128, 256, mode)
            );
            let down: Option<Fx32<3>> = x.checked_rescale(mode);
            assert_eq!(
                down.map(|v| v.raw() as i128),
                Some(exact_round(raw as i128, 32, mode))
            );
            let dec: Dec32<1> = x.saturating_to_dec(mode);
            let want = exact_round((raw as i128) * 10, 256, mode);
            assert_eq!(dec.raw() as i128, want);
            assert_eq!(
                x.checked_to_dec::<1>(mode).map(|v| v.raw() as i128),
                Some(want)
            );
        }
    }
}

/// Every Dec32<2> in a 16-bit window: display rounding, rescale and integer
/// division.
#[test]
fn dec2_rounding_window() {
    for raw in i16::MIN as i32..=i16::MAX as i32 {
        for mode in MODES {
            let x = Dec32::<2>::from_raw(raw);
            assert_eq!(
                x.round_to_int(mode) as i128,
                exact_round(raw as i128, 100, mode)
            );
            let down: Option<Dec32<1>> = x.checked_rescale(mode);
            assert_eq!(
                down.map(|v| v.raw() as i128),
                Some(exact_round(raw as i128, 10, mode))
            );
            for k in [-7, -2, -1, 1, 2, 3, 10] {
                let got = x.checked_div_int(k, mode).map(|v| v.raw() as i128);
                assert_eq!(got, Some(exact_round(raw as i128, k as i128, mode)));
            }
        }
    }
}

/// Every pair of Dec32<1> in a 9-bit window: the decimal product into the
/// same format, into an integer, and (exactly) into three digits; the
/// decimal quotient into the same three formats and with the divisor
/// scaled up.
#[test]
fn dec1_mul_window() {
    for a in -256i32..=255 {
        for b in -256i32..=255 {
            let (x, y) = (Dec32::<1>::from_raw(a), Dec32::<1>::from_raw(b));
            let prod = (a as i128) * (b as i128);
            for mode in MODES {
                let same: Option<Dec32<1>> = x.checked_mul_to(y, mode);
                assert_eq!(
                    same.map(|v| v.raw() as i128),
                    Some(exact_round(prod, 10, mode))
                );
                // The product at one scale is the same value.
                assert_eq!(x.checked_mul(y, mode), same);
                assert_eq!(Some(x.saturating_mul(y, mode)), same);
                let int: Option<Dec32<0>> = x.checked_mul_to(y, mode);
                assert_eq!(
                    int.map(|v| v.raw() as i128),
                    Some(exact_round(prod, 100, mode))
                );
                let wide: Option<Dec32<3>> = x.checked_mul_to(y, mode);
                assert_eq!(wide.map(|v| v.raw() as i128), Some(prod * 10));
                // The quotient into the same format, into integers (the
                // divisor scaled up) and into three digits.
                let (n, d) = (a as i128, b as i128);
                let same = x.checked_div(y, mode).map(|v| v.raw() as i128);
                let int: Option<Dec32<0>> = x.checked_div_to(y, mode);
                let wide: Option<Dec32<3>> = x.checked_div_to(y, mode);
                if b == 0 {
                    assert_eq!((same, int, wide), (None, None, None));
                } else {
                    assert_eq!(same, Some(exact_round(n * 10, d, mode)));
                    assert_eq!(int.map(|v| v.raw() as i128), Some(exact_round(n, d, mode)));
                    assert_eq!(
                        wide.map(|v| v.raw() as i128),
                        Some(exact_round(n * 1000, d, mode))
                    );
                }
                // Dec32<2> / Dec32<0> -> Dec32<1>: the divisor times ten.
                let down: Option<Dec32<1>> =
                    Dec32::<2>::from_raw(a).checked_div_to(Dec32::<0>::from_raw(b), mode);
                assert_eq!(
                    down.map(|v| v.raw() as i128),
                    (b != 0).then(|| exact_round(n, d * 10, mode))
                );
            }
        }
    }
}

/// Every short decimal text under every flag: each value of up to three
/// digits and both signs, in four formats of the 32-bit type, two of the
/// 64-bit type and two rounded binary ones, under 64 format specifications
/// with every width up to nine and every precision up to four. The
/// reference writes the text with strings; with no fractional digit and no
/// precision it is `core::fmt` writing the integer.
#[test]
fn display_flags_short_texts() {
    use safenum::Rounding::Floor;
    for raw in -1100i32..=1100 {
        for w in 0usize..=9 {
            for p in 0usize..=4 {
                let wide = raw as i128;
                for (flags, text) in flag_texts!(Dec32::<0>::from_raw(raw), w, p) {
                    assert_eq!(text, display_ref(wide, 0, flags), "{raw} {flags:?}");
                }
                for (flags, text) in flag_texts!(Dec32::<1>::from_raw(raw), w, p) {
                    assert_eq!(text, display_ref(wide, 1, flags), "{raw} {flags:?}");
                }
                for (flags, text) in flag_texts!(Dec32::<2>::from_raw(raw), w, p) {
                    assert_eq!(text, display_ref(wide, 2, flags), "{raw} {flags:?}");
                }
                for (flags, text) in flag_texts!(Dec32::<4>::from_raw(raw), w, p) {
                    assert_eq!(text, display_ref(wide, 4, flags), "{raw} {flags:?}");
                }
                for (flags, text) in flag_texts!(Dec64::<0>::from_raw(raw as i64), w, p) {
                    assert_eq!(text, display_ref(wide, 0, flags), "{raw} {flags:?}");
                }
                for (flags, text) in flag_texts!(Dec64::<3>::from_raw(raw as i64), w, p) {
                    assert_eq!(text, display_ref(wide, 3, flags), "{raw} {flags:?}");
                }
                // A binary value shown exactly: raw / 4 with two digits,
                // and the integer raw.
                let quarter = Fx32::<2>::from_raw(raw).display::<2>(Floor);
                for (flags, text) in flag_texts!(quarter, w, p) {
                    assert_eq!(text, display_ref(wide * 25, 2, flags), "{raw} {flags:?}");
                }
                let whole = Fx32::<0>::from_raw(raw).display::<0>(Floor);
                for (flags, text) in flag_texts!(whole, w, p) {
                    assert_eq!(text, display_ref(wide, 0, flags), "{raw} {flags:?}");
                }
                // The reference itself, against the integer of core::fmt.
                for (flags, text) in flag_texts!(raw, w, p) {
                    if flags.precision.is_none() {
                        assert_eq!(text, display_ref(wide, 0, flags), "{raw} {flags:?}");
                    }
                }
            }
        }
    }
    // Without flags the text is unchanged, and `parse` reads it back.
    for raw in -1100i32..=1100 {
        let x = Dec32::<2>::from_raw(raw);
        assert_eq!(Dec32::parse(&format!("{x}")), Ok(x));
        assert_eq!(format!("{x:.2}"), format!("{x}"));
    }
}

/// Decimal text into a binary value: every text of up to six characters
/// over an alphabet that holds the grammar, the digits that make and break a
/// tie, and two intruders, in the six modes, for three formats of the
/// 32-bit type and two of the 64-bit type. The reference rounds with big
/// integers; for these short texts it is itself compared with the rounded
/// quotient of the definition, in 128 bits.
#[test]
fn fx_parse_short_texts() {
    const ALPHABET: [char; 8] = ['-', '.', '0', '2', '5', '9', '+', 'e'];
    let mut texts = vec![String::new()];
    let mut from = 0;
    for _ in 0..6 {
        let upto = texts.len();
        for i in from..upto {
            for c in ALPHABET {
                let mut t = texts[i].clone();
                t.push(c);
                texts.push(t);
            }
        }
        from = upto;
    }
    assert_eq!(texts.len(), 299_593);
    let mut accepted = 0;
    for t in &texts {
        // The decimal reader of the library accepts the same grammar; with
        // nine digits it holds every fractional part of these texts.
        let decimal = parse_ref(t, 9);
        for mode in MODES {
            let narrow = [
                (Fx32::<0>::parse(t, mode).map(|v| v.raw() as i128), 0),
                (Fx32::<1>::parse(t, mode).map(|v| v.raw() as i128), 1),
                (Fx32::<16>::parse(t, mode).map(|v| v.raw() as i128), 16),
            ];
            for (got, f) in narrow {
                assert_eq!(got, fx32_parse_ref(t, f, mode), "{t:?} F={f} {mode:?}");
                // The definition: the value is num / 10^9 exactly.
                if let Ok(num) = wide_decimal(t) {
                    let want = exact_round(num << f, 1_000_000_000, mode);
                    assert_eq!(got.ok(), fit(want), "{t:?} F={f} {mode:?}");
                } else {
                    assert_eq!(got.is_err(), decimal.is_err(), "{t:?}");
                }
            }
            let wide = [
                (Fx64::<1>::parse(t, mode).map(|v| v.raw() as i128), 1),
                (Fx64::<40>::parse(t, mode).map(|v| v.raw() as i128), 40),
            ];
            for (got, f) in wide {
                assert_eq!(got, fx64_parse_ref(t, f, mode), "{t:?} F={f} {mode:?}");
                if let Ok(num) = wide_decimal(t) {
                    // Six characters: below 10^6, in units of 10^-9.
                    let want = exact_round(num << f, 1_000_000_000, mode);
                    assert_eq!(got, Ok(want), "{t:?} F={f} {mode:?}");
                }
            }
        }
        accepted += usize::from(wide_decimal(t).is_ok());
    }
    assert!(accepted > 10_000, "{accepted} texts of the grammar");
}

/// The value of a short decimal text in units of `10^-9`, read by the
/// reference of the decimal type without its range check: at most six
/// characters, so at most five fractional digits and a magnitude below
/// `10^6`.
fn wide_decimal(text: &str) -> Result<i128, safenum::ParseDecError> {
    // Dec64<9> holds every such value; its reader is checked on its own.
    common::parse_ref64(text, 9)
}

/// Every text of up to six characters over an alphabet that holds all the
/// characters of the grammar and some intruders, for three formats.
#[test]
fn parse_short_texts() {
    const ALPHABET: [char; 8] = ['-', '.', '0', '1', '9', '+', ' ', 'e'];
    let mut texts = vec![String::new()];
    let mut from = 0;
    for _ in 0..6 {
        let upto = texts.len();
        for i in from..upto {
            for c in ALPHABET {
                let mut t = texts[i].clone();
                t.push(c);
                texts.push(t);
            }
        }
        from = upto;
    }
    assert_eq!(texts.len(), 299_593);
    for t in &texts {
        assert_eq!(
            Dec32::<0>::parse(t).map(|v| v.raw() as i128),
            parse_ref(t, 0),
            "{t:?}"
        );
        assert_eq!(
            Dec32::<2>::parse(t).map(|v| v.raw() as i128),
            parse_ref(t, 2),
            "{t:?}"
        );
        assert_eq!(
            Dec32::<9>::parse(t).map(|v| v.raw() as i128),
            parse_ref(t, 9),
            "{t:?}"
        );
    }
}

/// Every raw value below 2^18 in four formats, every mode: the definition,
/// and the result never decreases as the input grows.
#[test]
fn sqrt_small_raws() {
    for mode in MODES {
        let mut prev = [0i32; 4];
        for raw in 0i32..1 << 18 {
            let got = [
                (
                    Fx32::<0>::from_raw(raw).checked_sqrt(mode).map(|x| x.raw()),
                    (raw as u128),
                ),
                (
                    Fx32::<7>::from_raw(raw).checked_sqrt(mode).map(|x| x.raw()),
                    (raw as u128) << 7,
                ),
                (
                    Fx32::<30>::from_raw(raw)
                        .checked_sqrt(mode)
                        .map(|x| x.raw()),
                    (raw as u128) << 30,
                ),
                (
                    Dec32::<3>::from_raw(raw)
                        .checked_sqrt(mode)
                        .map(|x| x.raw()),
                    raw as u128 * 1000,
                ),
            ];
            for (i, (r, n)) in got.into_iter().enumerate() {
                let r = r.expect("non-negative");
                assert!(
                    r >= 0 && is_rounded_sqrt(n, mode, r as u128),
                    "#{i} {raw} {mode:?} -> {r}"
                );
                assert!(r >= prev[i], "#{i} {raw} {mode:?}: not monotonic");
                prev[i] = r;
            }
        }
    }
}

/// The top of the range: the largest inputs of the widest radicands, where
/// the rounded-up root is closest to the i32 limit.
#[test]
fn sqrt_top_of_range() {
    for mode in MODES {
        for raw in i32::MAX - 100_000..=i32::MAX {
            let r = Fx32::<30>::from_raw(raw)
                .checked_sqrt(mode)
                .expect("non-negative")
                .raw();
            assert!(r > 0 && is_rounded_sqrt((raw as u128) << 30, mode, r as u128));
            let r = Dec32::<9>::from_raw(raw)
                .checked_sqrt(mode)
                .expect("non-negative")
                .raw();
            assert!(r > 0 && is_rounded_sqrt(raw as u128 * 1_000_000_000, mode, r as u128));
        }
    }
}

/// Interpolation on a small window, in full: every pair of ends in -9..=9,
/// every weight of four weight formats (denominators 8, 64, 10 and 100),
/// every mode.
#[test]
fn lerp_small_window() {
    fn chk(a: i32, b: i32, t: i32, den: i32, got: Option<i32>, mode: safenum::Rounding) {
        let n = a as i128 * den as i128 + (b as i128 - a as i128) * t as i128;
        let got = got.expect("weight in range") as i128;
        assert!(
            is_rounded_quotient(n, den as i128, mode, got),
            "{a}->{b} {t}/{den} {mode:?} = {got}"
        );
    }
    for a in -9..=9 {
        for b in -9..=9 {
            for mode in MODES {
                let (xa, xb) = (Fx32::<3>::from_raw(a), Fx32::<3>::from_raw(b));
                for t in 0..=64 {
                    chk(
                        a,
                        b,
                        t,
                        64,
                        xa.checked_lerp(xb, Fx32::<6>::from_raw(t), mode)
                            .map(|x| x.raw()),
                        mode,
                    );
                }
                for t in 0..=8 {
                    chk(
                        a,
                        b,
                        t,
                        8,
                        xa.checked_lerp(xb, Fx32::<3>::from_raw(t), mode)
                            .map(|x| x.raw()),
                        mode,
                    );
                }
                let (da, db) = (Dec32::<1>::from_raw(a), Dec32::<1>::from_raw(b));
                for t in 0..=100 {
                    chk(
                        a,
                        b,
                        t,
                        100,
                        da.checked_lerp(db, Dec32::<2>::from_raw(t), mode)
                            .map(|x| x.raw()),
                        mode,
                    );
                }
                for t in 0..=10 {
                    chk(
                        a,
                        b,
                        t,
                        10,
                        da.checked_lerp(db, Dec32::<1>::from_raw(t), mode)
                            .map(|x| x.raw()),
                        mode,
                    );
                }
            }
        }
    }
}

/// Every three-point table with the first point at 0, the others in 1..=6
/// and values in -3..=3, read at
/// every abscissa from -1 to 7, every mode.
#[test]
fn interp_small_tables() {
    for x1 in 1..=5 {
        for x2 in x1 + 1..=6 {
            for y0 in -3..=3 {
                for y1 in -3..=3 {
                    for y2 in -3..=3 {
                        let (px, py) = ([0, x1, x2], [y0, y1, y2]);
                        let xs = px.map(Fx32::<4>::from_raw);
                        let ys = py.map(Fx32::<9>::from_raw);
                        let dxs = px.map(Dec32::<0>::from_raw);
                        let dys = py.map(Dec32::<5>::from_raw);
                        for x in -1..=7 {
                            for mode in MODES {
                                let got = Fx32::<4>::from_raw(x)
                                    .checked_interp(&xs, &ys, mode)
                                    .map(|v| v.raw());
                                let dgot = Dec32::<0>::from_raw(x)
                                    .checked_interp(&dxs, &dys, mode)
                                    .map(|v| v.raw());
                                assert_eq!(got, dgot);
                                if x < 0 || x > x2 {
                                    assert_eq!(got, None);
                                    continue;
                                }
                                let i = if x < x1 { 0 } else { 1 };
                                let den = (px[i + 1] - px[i]) as i128;
                                let n = py[i] as i128 * den
                                    + (py[i + 1] - py[i]) as i128 * (x - px[i]) as i128;
                                let got = got.expect("inside the table") as i128;
                                assert!(
                                    is_rounded_quotient(n, den, mode, got),
                                    "{px:?} {py:?} x={x} {mode:?} = {got}"
                                );
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Reciprocal of every raw value in -4096..=4096, in three formats of each
/// type, every mode.
#[test]
fn recip_small_raws() {
    for raw in -4096i32..=4096 {
        for mode in MODES {
            let all = [
                (
                    Fx32::<0>::from_raw(raw)
                        .checked_recip(mode)
                        .map(|x| x.raw()),
                    1i128,
                ),
                (
                    Fx32::<5>::from_raw(raw)
                        .checked_recip(mode)
                        .map(|x| x.raw()),
                    1 << 10,
                ),
                (
                    Fx32::<12>::from_raw(raw)
                        .checked_recip(mode)
                        .map(|x| x.raw()),
                    1 << 24,
                ),
                (
                    Dec32::<0>::from_raw(raw)
                        .checked_recip(mode)
                        .map(|x| x.raw()),
                    1,
                ),
                (
                    Dec32::<2>::from_raw(raw)
                        .checked_recip(mode)
                        .map(|x| x.raw()),
                    10_000,
                ),
                (
                    Dec32::<4>::from_raw(raw)
                        .checked_recip(mode)
                        .map(|x| x.raw()),
                    100_000_000,
                ),
            ];
            for (i, (got, num)) in all.into_iter().enumerate() {
                if raw == 0 {
                    assert_eq!(got, None);
                } else {
                    let got = got.expect("in range") as i128;
                    assert!(
                        is_rounded_quotient(num, raw as i128, mode, got),
                        "#{i} {raw} {mode:?} = {got}"
                    );
                }
            }
        }
    }
}

/// Hypotenuse of every pair of raw values in -200..=200, every mode.
#[test]
fn hypot_small_raws() {
    for a in -200i32..=200 {
        for b in -200i32..=200 {
            let n = (a * a + b * b) as u128;
            for mode in MODES {
                let r = Fx32::<9>::from_raw(a)
                    .checked_hypot(Fx32::from_raw(b), mode)
                    .expect("small")
                    .raw();
                assert!(
                    r >= 0 && is_rounded_sqrt(n, mode, r as u128),
                    "{a} {b} {mode:?} = {r}"
                );
                let d = Dec32::<3>::from_raw(a)
                    .checked_hypot(Dec32::from_raw(b), mode)
                    .expect("small")
                    .raw();
                assert_eq!(r, d);
            }
        }
    }
}

/// The three exponentials on every argument for which the result is
/// neither zero nor out of range, with a margin on both sides, in four
/// small formats and every mode.
#[test]
fn exp_whole_window() {
    fn fx<const F: u32>(base: Base) {
        let den = 1u64 << F;
        let (lo, hi) = exp_window(base, den);
        for raw in lo - 40..=hi + 40 {
            let y = exp_ref(base, raw as i64, den, den);
            let x = Fx32::<F>::from_raw(raw);
            for mode in MODES {
                let got = match base {
                    Base::Two => x.checked_exp2(mode),
                    Base::E => x.checked_exp(mode),
                    Base::Ten => x.checked_exp10(mode),
                }
                .map(|r| r.raw());
                if let Err(e) = check_faithful(got, &y, mode) {
                    panic!("Fx32<{F}> {base:?} {raw} {mode:?}: {e}");
                }
            }
        }
    }
    fn dec<const D: u32>(base: Base) {
        let den = 10u64.pow(D);
        let (lo, hi) = exp_window(base, den);
        for raw in lo - 40..=hi + 40 {
            let y = exp_ref(base, raw as i64, den, den);
            let x = Dec32::<D>::from_raw(raw);
            for mode in MODES {
                let got = match base {
                    Base::Two => x.checked_exp2(mode),
                    Base::E => x.checked_exp(mode),
                    Base::Ten => x.checked_exp10(mode),
                }
                .map(|r| r.raw());
                if let Err(e) = check_faithful(got, &y, mode) {
                    panic!("Dec32<{D}> {base:?} {raw} {mode:?}: {e}");
                }
            }
        }
    }
    for base in [Base::Two, Base::E, Base::Ten] {
        fx::<0>(base);
        fx::<7>(base);
        dec::<0>(base);
        dec::<2>(base);
    }
}

/// The three logarithms on every raw value up to 12 000, in four small
/// formats and every mode.
#[test]
fn log_small_arguments() {
    const TOP: i32 = 12_000;
    fn fx<const F: u32>(base: Base) {
        let den = 1u64 << F;
        for raw in 1..=TOP {
            let (neg, y) = log_ref(base, raw as u64, den, den);
            let x = Fx32::<F>::from_raw(raw);
            for mode in MODES {
                let got = match base {
                    Base::Two => x.checked_log2(mode),
                    Base::E => x.checked_ln(mode),
                    Base::Ten => x.checked_log10(mode),
                }
                .map(|r| r.raw());
                if let Err(e) = check_faithful_signed(got, neg, &y, mode, &log_eta(den)) {
                    panic!("Fx32<{F}> {base:?} {raw} {mode:?}: {e}");
                }
            }
        }
    }
    fn dec<const D: u32>(base: Base) {
        let den = 10u64.pow(D);
        for raw in 1..=TOP {
            let (neg, y) = log_ref(base, raw as u64, den, den);
            let x = Dec32::<D>::from_raw(raw);
            for mode in MODES {
                let got = match base {
                    Base::Two => x.checked_log2(mode),
                    Base::E => x.checked_ln(mode),
                    Base::Ten => x.checked_log10(mode),
                }
                .map(|r| r.raw());
                if let Err(e) = check_faithful_signed(got, neg, &y, mode, &log_eta(den)) {
                    panic!("Dec32<{D}> {base:?} {raw} {mode:?}: {e}");
                }
            }
        }
    }
    for base in [Base::Two, Base::E, Base::Ten] {
        fx::<0>(base);
        fx::<7>(base);
        dec::<0>(base);
        dec::<2>(base);
    }
}

/// Every power of every raw value from -120 to 120 with an exponent from
/// -24 to 24, in four small formats and every mode.
#[test]
fn powi_small_arguments() {
    fn fx<const F: u32>() {
        for raw in -120..=120 {
            for n in -24..=24 {
                let spec = powi_spec(raw, n, 1 << F);
                for mode in MODES {
                    let got = Fx32::<F>::from_raw(raw).checked_powi(n, mode);
                    if let Err(e) = spec.check(got.map(|r| r.raw()), mode) {
                        panic!("Fx32<{F}> {raw}^{n} {mode:?}: {e}");
                    }
                }
            }
        }
    }
    fn dec<const D: u32>() {
        for raw in -120..=120 {
            for n in -24..=24 {
                let spec = powi_spec(raw, n, 10u64.pow(D));
                for mode in MODES {
                    let got = Dec32::<D>::from_raw(raw).checked_powi(n, mode);
                    if let Err(e) = spec.check(got.map(|r| r.raw()), mode) {
                        panic!("Dec32<{D}> {raw}^{n} {mode:?}: {e}");
                    }
                }
            }
        }
    }
    fx::<0>();
    fx::<5>();
    dec::<0>();
    dec::<1>();
}

/// Every small base with every small exponent, fractional ones included,
/// in four small formats.
#[test]
fn pow_small_arguments() {
    fn fx<const F: u32>() {
        for raw in -8..=130 {
            for exp in -70..=70 {
                let spec = pow_spec(raw, exp, 1 << F);
                for mode in MODES {
                    let got = Fx32::<F>::from_raw(raw).checked_pow(Fx32::from_raw(exp), mode);
                    if let Err(e) = spec.check(got.map(|r| r.raw()), mode) {
                        panic!("Fx32<{F}> {raw}^{exp} {mode:?}: {e}");
                    }
                }
            }
        }
    }
    fn dec<const D: u32>() {
        for raw in -8..=130 {
            for exp in -70..=70 {
                let spec = pow_spec(raw, exp, 10u64.pow(D));
                for mode in MODES {
                    let got = Dec32::<D>::from_raw(raw).checked_pow(Dec32::from_raw(exp), mode);
                    if let Err(e) = spec.check(got.map(|r| r.raw()), mode) {
                        panic!("Dec32<{D}> {raw}^{exp} {mode:?}: {e}");
                    }
                }
            }
        }
    }
    fx::<3>();
    fx::<5>();
    dec::<1>();
    dec::<2>();
}

/// Every small coding against every raw integer of a 10-bit window and
/// every value around it: exact decoding, the rounded quotient in the six
/// modes, and the four answers of a signal with reserved codes.
#[test]
fn signal_small_codings() {
    for f in (-8i32..=8).filter(|f| *f != 0) {
        for o in [-37i32, -1, 0, 5, 100] {
            let coding = Linear::<1>::new(Dec32::from_raw(f), Dec32::from_raw(o)).unwrap();
            let def = SignalDef {
                coding,
                raw_min: -100,
                raw_max: 250,
                not_available: Some(255),
                error: Some(-50),
            };
            for raw in -512i64..=511 {
                let want = raw as i128 * f as i128 + o as i128;
                let value = coding.checked_decode(raw);
                assert_eq!(value.map(|v| v.raw() as i128), Some(want));
                let signal = def.decode(raw);
                match raw {
                    255 => assert_eq!(signal, Signal::NotAvailable),
                    -50 => assert_eq!(signal, Signal::Error),
                    -100..=250 => assert_eq!(Some(signal), value.map(Signal::Valid)),
                    _ => assert_eq!(signal, Signal::OutOfRange),
                }
            }
            for v in -4200i32..=4200 {
                for mode in MODES {
                    let x = Dec32::<1>::from_raw(v);
                    let want = exact_round((v - o) as i128, f as i128, mode);
                    assert_eq!(coding.encode(x, mode) as i128, want);
                    let sendable = (-100..=250).contains(&want) && want != -50;
                    assert_eq!(
                        def.checked_encode(x, mode).map(|q| q as i128),
                        sendable.then_some(want)
                    );
                }
            }
        }
    }
}

/// The sine and cosine of every 14-bit raw value of either sign, in six
/// small formats: several turns in the coarse ones.
#[test]
fn trig_small_arguments() {
    fn fx<const F: u32>() {
        for raw in -(1 << 13)..=1 << 13 {
            for mode in MODES {
                let x = Fx32::<F>::from_raw(raw);
                for (cosine, got) in [(false, x.sin(mode)), (true, x.cos(mode))] {
                    if let Err(e) = check_trig(got.raw(), raw, 1 << F, cosine, mode) {
                        panic!("Fx32<{F}> {raw} cosine {cosine} {mode:?}: {e}");
                    }
                }
            }
        }
    }
    fn dec<const D: u32>() {
        for raw in -(1 << 13)..=1 << 13 {
            for mode in MODES {
                let x = Dec32::<D>::from_raw(raw);
                for (cosine, got) in [(false, x.sin(mode)), (true, x.cos(mode))] {
                    if let Err(e) = check_trig(got.raw(), raw, 10u64.pow(D), cosine, mode) {
                        panic!("Dec32<{D}> {raw} cosine {cosine} {mode:?}: {e}");
                    }
                }
            }
        }
    }
    fx::<0>();
    fx::<6>();
    fx::<12>();
    dec::<0>();
    dec::<2>();
    dec::<3>();
}

/// Every pair of small coordinates, in small and in the finest formats:
/// every quotient of two integers up to 48 in magnitude, in every octant.
#[test]
fn atan2_small_arguments() {
    fn fx<const F: u32>() {
        for y in -48..=48 {
            for x in -48..=48 {
                for mode in MODES {
                    let got = Fx32::<F>::from_raw(y).checked_atan2(Fx32::from_raw(x), mode);
                    if let Err(e) = check_atan2(got.map(|v| v.raw()), y, x, 1 << F, mode) {
                        panic!("Fx32<{F}> atan2({y}, {x}) {mode:?}: {e}");
                    }
                }
            }
        }
    }
    fn dec<const D: u32>() {
        for y in -48..=48 {
            for x in -48..=48 {
                for mode in MODES {
                    let got = Dec32::<D>::from_raw(y).checked_atan2(Dec32::from_raw(x), mode);
                    if let Err(e) = check_atan2(got.map(|v| v.raw()), y, x, 10u64.pow(D), mode) {
                        panic!("Dec32<{D}> atan2({y}, {x}) {mode:?}: {e}");
                    }
                }
            }
        }
    }
    fx::<0>();
    fx::<6>();
    fx::<12>();
    fx::<30>();
    dec::<0>();
    dec::<2>();
    dec::<3>();
    dec::<9>();
}

/// The low-pass filter on small values, every start, input, shift and mode:
/// it moves towards a constant input without passing it, reaches it within
/// the documented number of samples, and stays.
#[test]
fn low_pass_small_steps() {
    for shift in 0..=5u32 {
        for y0 in -40..=40 {
            for x in -40..=40 {
                for mode in MODES {
                    let mut filter = LowPass::<8>::new(shift, Fx32::from_raw(y0), mode).unwrap();
                    let (mut last, mut steps) = (y0, 0u32);
                    while last != x {
                        let y = filter.update(Fx32::from_raw(x)).raw();
                        let towards = if y0 < x {
                            last <= y && y <= x
                        } else {
                            x <= y && y <= last
                        };
                        assert!(towards, "{y0} {x} {shift} {mode:?}");
                        last = y;
                        steps += 1;
                        assert!(steps <= 45 << shift, "{y0} {x} {shift} {mode:?}");
                    }
                    assert_eq!(filter.update(Fx32::from_raw(x)).raw(), x);
                }
            }
        }
    }
}

/// The low-pass filter over every sequence of three small samples: the
/// output stays between the smallest and the largest value seen.
#[test]
fn low_pass_small_sequences() {
    let values = [-9, -4, -1, 0, 1, 2, 7];
    for shift in 0..=4u32 {
        for mode in MODES {
            for y0 in values {
                for a in values {
                    for b in values {
                        for c in values {
                            let mut filter =
                                LowPass::<8>::new(shift, Fx32::from_raw(y0), mode).unwrap();
                            let (mut lo, mut hi) = (y0, y0);
                            for x in [a, b, c] {
                                let y = filter.update(Fx32::from_raw(x)).raw();
                                (lo, hi) = (lo.min(x), hi.max(x));
                                assert!(lo <= y && y <= hi, "{y0} {a} {b} {c} {shift} {mode:?}");
                            }
                        }
                    }
                }
            }
        }
    }
}

/// The moving average of every triple of small samples, in windows of two
/// and three: the mean of the window, rounded as the mode defines.
#[test]
fn moving_average_small_windows() {
    for a in -12..=12 {
        for b in -12..=12 {
            for c in -12..=12 {
                for mode in MODES {
                    let mut two = MovingAverage::<8, 2>::new();
                    let mut three = MovingAverage::<8, 3>::new();
                    for x in [a, b, c] {
                        two.update(Fx32::from_raw(x));
                        three.update(Fx32::from_raw(x));
                    }
                    let q = two.value(mode).unwrap().raw();
                    assert!(is_rounded_quotient((b + c) as i128, 2, mode, q as i128));
                    let q = three.value(mode).unwrap().raw();
                    assert!(is_rounded_quotient((a + b + c) as i128, 3, mode, q as i128));
                }
            }
        }
    }
}

/// The integrator on small steps, limits and samples: the value is the
/// rounded product of the step and of the sum, the sum being held where one
/// more sample would leave the limits.
#[test]
fn integrator_small_cases() {
    for dt in 1..=6i32 {
        for (min, max) in [(-9, 9), (0, 7), (-7, 0), (-6, 20)] {
            let mut built = Vec::new();
            built.push((
                1i128,
                Integrator::<8>::new(
                    Fx32::<0>::from_raw(dt),
                    Fx32::from_raw(min),
                    Fx32::from_raw(max),
                )
                .unwrap(),
            ));
            built.push((
                4,
                Integrator::<8>::new(
                    Fx32::<2>::from_raw(dt),
                    Fx32::from_raw(min),
                    Fx32::from_raw(max),
                )
                .unwrap(),
            ));
            for (one, start) in built {
                for a in -15..=15 {
                    for b in -15..=15 {
                        let mut integral = start;
                        let mut sum = 0i128;
                        for x in [a, b] {
                            integral.saturating_update(Fx32::from_raw(x));
                            let next = sum + x as i128;
                            // Held: the product would leave the limits.
                            let inside = |s: i128| {
                                min as i128 * one <= s * dt as i128
                                    && s * dt as i128 <= max as i128 * one
                            };
                            if inside(next) {
                                sum = next;
                            } else {
                                while inside(sum + (x as i128).signum()) {
                                    sum += (x as i128).signum();
                                }
                            }
                            // At a limit: one more step either way would leave.
                            assert_eq!(
                                integral.is_saturated(),
                                !inside(sum + 1) || !inside(sum - 1),
                                "{dt} {min} {max} {a} {b}"
                            );
                            for mode in MODES {
                                let q = integral.value(mode).raw();
                                assert!(
                                    is_rounded_quotient(sum * dt as i128, one, mode, q as i128),
                                    "{dt} {min} {max} {a} {b} {mode:?}"
                                );
                                assert!(min <= q && q <= max);
                            }
                        }
                    }
                }
            }
        }
    }
    // Limits that hold no whole step: refused.
    for dt in 1..=6i32 {
        for min in -7..=0 {
            for max in 0..=7 {
                let built = Integrator::<8>::new(
                    Fx32::<1>::from_raw(dt),
                    Fx32::from_raw(min),
                    Fx32::from_raw(max),
                );
                assert_eq!(
                    built.is_some(),
                    2 * max >= dt || 2 * min <= -dt,
                    "{dt} {min} {max}"
                );
            }
        }
    }
}

/// The 64-bit types on every pair of small raw values: products, quotients
/// and both conversions satisfy the definition of each mode, read on the
/// remainder, and agree with the 64-bit definition of the 32-bit tests.
#[test]
fn wide_types_small_values() {
    for a in -70i64..=70 {
        for b in -70i64..=70 {
            for mode in MODES {
                let (wa, wb) = (a as i128, b as i128);
                // Fx64<3>: eighths. Dec64<1>: tenths.
                let p = Fx64::<3>::from_raw(a)
                    .checked_mul(Fx64::from_raw(b), mode)
                    .unwrap()
                    .raw();
                assert!(
                    is_rounded_quotient_wide(wa * wb, 8, mode, p as i128),
                    "{a} {b} {mode:?}"
                );
                assert!(is_rounded_quotient(wa * wb, 8, mode, p as i128));
                let p = Dec64::<1>::from_raw(a)
                    .checked_mul(Dec64::from_raw(b), mode)
                    .unwrap()
                    .raw();
                assert!(
                    is_rounded_quotient_wide(wa * wb, 10, mode, p as i128),
                    "{a} {b} {mode:?}"
                );
                assert!(is_rounded_quotient(wa * wb, 10, mode, p as i128));
                let q = Fx64::<3>::from_raw(a).checked_div(Fx64::from_raw(b), mode);
                let r = Dec64::<1>::from_raw(a).checked_div(Dec64::from_raw(b), mode);
                if b == 0 {
                    assert!(q.is_none() && r.is_none());
                } else {
                    let (q, r) = (q.unwrap().raw() as i128, r.unwrap().raw() as i128);
                    assert!(is_rounded_quotient(wa * 8, wb, mode, q), "{a} {b} {mode:?}");
                    assert!(
                        is_rounded_quotient(wa * 10, wb, mode, r),
                        "{a} {b} {mode:?}"
                    );
                    // The remainder form needs a positive divisor.
                    let s = wb.signum();
                    assert!(is_rounded_quotient_wide(s * wa * 8, s * wb, mode, q));
                    assert!(is_rounded_quotient_wide(s * wa * 10, s * wb, mode, r));
                }
            }
        }
    }
    for a in -3000i64..=3000 {
        for mode in MODES {
            let wa = a as i128;
            let x = Dec64::<2>::from_raw(a)
                .checked_to_fx::<5>(mode)
                .unwrap()
                .raw();
            assert!(
                is_rounded_quotient_wide(wa * 32, 100, mode, x as i128),
                "{a} {mode:?}"
            );
            let y = Fx64::<5>::from_raw(a)
                .checked_to_dec::<2>(mode)
                .unwrap()
                .raw();
            assert!(
                is_rounded_quotient_wide(wa * 100, 32, mode, y as i128),
                "{a} {mode:?}"
            );
            let i = Fx64::<5>::from_raw(a).round_to_int(mode);
            assert!(is_rounded_quotient_wide(wa, 32, mode, i as i128));
            let i = Dec64::<2>::from_raw(a).round_to_int(mode);
            assert!(is_rounded_quotient_wide(wa, 100, mode, i as i128));
        }
    }
}

/// The functions of the 64-bit types on every small raw value: the square
/// root, the reciprocal, the hypotenuse, and the product and the quotient
/// of two formats into a third, against the definitions of the 32-bit
/// tests. Fx64<3> is in eighths and Dec64<1> in tenths.
#[test]
fn wide_functions_small_values() {
    for a in -300i64..=300 {
        for mode in MODES {
            let wa = a as i128;
            let (x, u) = (Fx64::<3>::from_raw(a), Dec64::<1>::from_raw(a));
            match (x.checked_sqrt(mode), u.checked_sqrt(mode)) {
                (Some(r), Some(s)) => {
                    assert!(a >= 0);
                    let (r, s) = (r.raw() as u128, s.raw() as u128);
                    assert!(is_rounded_sqrt(a as u128 * 8, mode, r), "{a} {mode:?}");
                    assert!(is_rounded_sqrt(a as u128 * 10, mode, s), "{a} {mode:?}");
                }
                (None, None) => assert!(a < 0),
                other => panic!("{a} {mode:?} {other:?}"),
            }
            match (x.checked_recip(mode), u.checked_recip(mode)) {
                (Some(r), Some(s)) => {
                    let (r, s) = (r.raw() as i128, s.raw() as i128);
                    assert!(is_rounded_quotient(64, wa, mode, r), "{a} {mode:?}");
                    assert!(is_rounded_quotient(100, wa, mode, s), "{a} {mode:?}");
                }
                (None, None) => assert!(a == 0),
                other => panic!("{a} {mode:?} {other:?}"),
            }
        }
    }
    for a in -70i64..=70 {
        for b in -70i64..=70 {
            for mode in MODES {
                let (wa, wb) = (a as i128, b as i128);
                let sum = (wa * wa + wb * wb) as u128;
                let r = Fx64::<3>::from_raw(a)
                    .checked_hypot(Fx64::from_raw(b), mode)
                    .unwrap()
                    .raw();
                assert!(is_rounded_sqrt(sum, mode, r as u128), "{a} {b} {mode:?}");
                let s = Dec64::<1>::from_raw(a).checked_hypot(Dec64::from_raw(b), mode);
                assert_eq!(s.map(Dec64::raw), Some(r));

                // Eighths by quarters into halves: a * b / 16. Hundredths by
                // tenths into tenths: a * b / 100. More bits or digits than
                // the product has: exact.
                let (x, y) = (Fx64::<3>::from_raw(a), Fx64::<2>::from_raw(b));
                let (u, v) = (Dec64::<2>::from_raw(a), Dec64::<1>::from_raw(b));
                let p: Fx64<1> = x.checked_mul_to(y, mode).unwrap();
                assert!(is_rounded_quotient(wa * wb, 16, mode, p.raw() as i128));
                assert_eq!(x.saturating_mul_to::<2, 1>(y, mode), p);
                let p: Dec64<1> = u.checked_mul_to(v, mode).unwrap();
                assert!(is_rounded_quotient(wa * wb, 100, mode, p.raw() as i128));
                assert_eq!(u.saturating_mul_to::<1, 1>(v, mode), p);
                let p: Fx64<7> = x.checked_mul_to(y, mode).unwrap();
                assert_eq!(p.raw() as i128, wa * wb * 4);
                let p: Dec64<5> = u.checked_mul_to(v, mode).unwrap();
                assert_eq!(p.raw() as i128, wa * wb * 100);

                // Quotients, scaled up and scaled down: eighths by quarters
                // into halves is a / b, into sixteenths 8 a / b, and eighths
                // by integers into halves a / (4 b); hundredths by tenths
                // into tenths is a / b, into thousandths 100 a / b, and
                // hundredths by integers into tenths a / (10 b).
                let int = (Fx64::<0>::from_raw(b), Dec64::<0>::from_raw(b));
                let quotients: [(Option<i64>, i128, i128); 6] = [
                    (x.checked_div_to::<2, 1>(y, mode).map(Fx64::raw), wa, wb),
                    (x.checked_div_to::<2, 4>(y, mode).map(Fx64::raw), wa * 8, wb),
                    (
                        x.checked_div_to::<0, 1>(int.0, mode).map(Fx64::raw),
                        wa,
                        wb * 4,
                    ),
                    (u.checked_div_to::<1, 1>(v, mode).map(Dec64::raw), wa, wb),
                    (
                        u.checked_div_to::<1, 3>(v, mode).map(Dec64::raw),
                        wa * 100,
                        wb,
                    ),
                    (
                        u.checked_div_to::<0, 1>(int.1, mode).map(Dec64::raw),
                        wa,
                        wb * 10,
                    ),
                ];
                for (got, n, d) in quotients {
                    match got {
                        Some(q) => assert!(
                            b != 0 && is_rounded_quotient(n, d, mode, q as i128),
                            "{n} / {d} {mode:?}: {q}"
                        ),
                        None => assert!(b == 0),
                    }
                }
                assert_eq!(
                    x.saturating_div_to::<0, 1>(int.0, mode),
                    x.checked_div_to::<0, 1>(int.0, mode)
                );
                assert_eq!(
                    u.saturating_div_to::<1, 3>(v, mode),
                    u.checked_div_to::<1, 3>(v, mode)
                );
            }
        }
    }
}

/// Every text of up to four characters over the alphabet of a decimal:
/// `Dec64` reads exactly what `Dec32` reads.
#[test]
fn dec64_parses_as_dec32() {
    let alphabet = ["", "-", ".", "0", "1", "9", "+", " "];
    for a in alphabet {
        for b in alphabet {
            for c in alphabet {
                for d in alphabet {
                    let text = format!("{a}{b}{c}{d}");
                    let wide = Dec64::<2>::parse(&text).map(|x| x.raw());
                    let narrow = Dec32::<2>::parse(&text).map(|x| x.raw() as i64);
                    assert_eq!(wide, narrow, "{text:?}");
                    assert_eq!(wide.map(|x| x as i128), parse_ref(&text, 2), "{text:?}");
                }
            }
        }
    }
}

/// The 64-bit sine and cosine of every 13-bit raw value of either sign, in
/// small formats (several turns in the coarse ones) and in the finest.
#[test]
fn trig64_small_arguments() {
    fn fx<const F: u32>() {
        for raw in -(1 << 12)..=1 << 12 {
            for mode in MODES {
                let x = Fx64::<F>::from_raw(raw);
                for (cosine, got) in [(false, x.sin(mode)), (true, x.cos(mode))] {
                    if let Err(e) = check_trig_wide(got.raw(), raw, 1 << F, cosine, mode) {
                        panic!("Fx64<{F}> {raw} cosine {cosine} {mode:?}: {e}");
                    }
                }
            }
        }
    }
    fn dec<const D: u32>() {
        for raw in -(1 << 12)..=1 << 12 {
            for mode in MODES {
                let x = Dec64::<D>::from_raw(raw);
                for (cosine, got) in [(false, x.sin(mode)), (true, x.cos(mode))] {
                    if let Err(e) = check_trig_wide(got.raw(), raw, 10u64.pow(D), cosine, mode) {
                        panic!("Dec64<{D}> {raw} cosine {cosine} {mode:?}: {e}");
                    }
                }
            }
        }
    }
    fx::<0>();
    fx::<6>();
    fx::<12>();
    fx::<62>();
    dec::<0>();
    dec::<2>();
    dec::<3>();
    dec::<18>();
}

/// Every pair of small coordinates through the 64-bit arctangent, in small
/// and in the finest formats: every quotient of two integers up to 32 in
/// magnitude, in every octant.
#[test]
fn atan2_64_small_arguments() {
    fn fx<const F: u32>() {
        for y in -32..=32 {
            for x in -32..=32 {
                for mode in MODES {
                    let got = Fx64::<F>::from_raw(y).checked_atan2(Fx64::from_raw(x), mode);
                    if let Err(e) = check_atan2_wide(got.map(|v| v.raw()), y, x, 1 << F, mode) {
                        panic!("Fx64<{F}> atan2({y}, {x}) {mode:?}: {e}");
                    }
                }
            }
        }
    }
    fn dec<const D: u32>() {
        for y in -32..=32 {
            for x in -32..=32 {
                for mode in MODES {
                    let got = Dec64::<D>::from_raw(y).checked_atan2(Dec64::from_raw(x), mode);
                    if let Err(e) = check_atan2_wide(got.map(|v| v.raw()), y, x, 10u64.pow(D), mode)
                    {
                        panic!("Dec64<{D}> atan2({y}, {x}) {mode:?}: {e}");
                    }
                }
            }
        }
    }
    fx::<0>();
    fx::<6>();
    fx::<62>();
    dec::<0>();
    dec::<3>();
    dec::<18>();
}

/// Interpolation on the 64-bit types, on three small windows in full: the
/// ends within nine steps of zero, of the largest value and of the smallest,
/// every weight of four weight formats (denominators 8, 64, 10 and 100),
/// every mode.
#[test]
fn lerp64_small_windows() {
    fn chk(a: i64, b: i64, t: i64, den: i64, got: Option<i64>, mode: safenum::Rounding) {
        let n = a as i128 * den as i128 + (b as i128 - a as i128) * t as i128;
        let got = got.expect("weight in range") as i128;
        assert!(
            is_rounded_quotient_wide(n, den as i128, mode, got),
            "{a}->{b} {t}/{den} {mode:?} = {got}"
        );
    }
    let window = |centre: i64| (0..=18i64).map(move |k| centre.saturating_add(k - 9));
    for centre in [0, i64::MAX - 9, i64::MIN + 9] {
        for a in window(centre) {
            for b in window(centre) {
                for mode in MODES {
                    let (xa, xb) = (Fx64::<3>::from_raw(a), Fx64::<3>::from_raw(b));
                    for t in 0..=64 {
                        let got = xa.checked_lerp(xb, Fx64::<6>::from_raw(t), mode);
                        chk(a, b, t, 64, got.map(|x| x.raw()), mode);
                    }
                    for t in 0..=8 {
                        let got = xa.checked_lerp(xb, Fx64::<3>::from_raw(t), mode);
                        chk(a, b, t, 8, got.map(|x| x.raw()), mode);
                    }
                    let (da, db) = (Dec64::<1>::from_raw(a), Dec64::<1>::from_raw(b));
                    for t in 0..=100 {
                        let got = da.checked_lerp(db, Dec64::<2>::from_raw(t), mode);
                        chk(a, b, t, 100, got.map(|x| x.raw()), mode);
                    }
                    for t in 0..=10 {
                        let got = da.checked_lerp(db, Dec64::<1>::from_raw(t), mode);
                        chk(a, b, t, 10, got.map(|x| x.raw()), mode);
                    }
                }
            }
        }
    }
    // The two ends of the range against each other, the same weights.
    for (a, b) in [(i64::MIN, i64::MAX), (i64::MAX, i64::MIN)] {
        for mode in MODES {
            for t in 0..=64 {
                let got = Fx64::<3>::from_raw(a).checked_lerp(
                    Fx64::from_raw(b),
                    Fx64::<6>::from_raw(t),
                    mode,
                );
                chk(a, b, t, 64, got.map(|x| x.raw()), mode);
            }
            for t in 0..=100 {
                let got = Dec64::<1>::from_raw(a).checked_lerp(
                    Dec64::from_raw(b),
                    Dec64::<2>::from_raw(t),
                    mode,
                );
                chk(a, b, t, 100, got.map(|x| x.raw()), mode);
            }
        }
    }
}

/// Every three-point table of the 64-bit types with the first point at 0,
/// the others in 1..=6 and values in -3..=3, read at every abscissa from -1
/// to 7, every mode; and the same tables moved to the top of the range.
#[test]
fn interp64_small_tables() {
    for shift in [0i64, i64::MAX - 6] {
        for x1 in 1..=5i64 {
            for x2 in x1 + 1..=6 {
                for y0 in -3..=3i64 {
                    for y1 in -3..=3 {
                        for y2 in -3..=3 {
                            let (px, py) = ([0, x1, x2].map(|x| x + shift), [y0, y1, y2]);
                            let xs = px.map(Fx64::<4>::from_raw);
                            let ys = py.map(Fx64::<9>::from_raw);
                            let dxs = px.map(Dec64::<0>::from_raw);
                            let dys = py.map(Dec64::<5>::from_raw);
                            for x in -1..=7i64 {
                                let Some(x) = x.checked_add(shift) else {
                                    continue;
                                };
                                for mode in MODES {
                                    let got = Fx64::<4>::from_raw(x)
                                        .checked_interp(&xs, &ys, mode)
                                        .map(|v| v.raw());
                                    let dgot = Dec64::<0>::from_raw(x)
                                        .checked_interp(&dxs, &dys, mode)
                                        .map(|v| v.raw());
                                    assert_eq!(got, dgot);
                                    if x < px[0] || x > px[2] {
                                        assert_eq!(got, None);
                                        continue;
                                    }
                                    let i = if x < px[1] { 0 } else { 1 };
                                    let den = (px[i + 1] - px[i]) as i128;
                                    let n = py[i] as i128 * den
                                        + (py[i + 1] - py[i]) as i128 * (x - px[i]) as i128;
                                    let got = got.expect("inside the table") as i128;
                                    assert!(
                                        is_rounded_quotient_wide(n, den, mode, got),
                                        "{px:?} {py:?} x={x} {mode:?} = {got}"
                                    );
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// A base beyond 32 bits, to move a small case where only 64 bits reach.
const FAR: i64 = 1 << 40;

/// The 64-bit coding on every small coding, raw integer and value of
/// `signal_small_codings`: the answers of the 32-bit coding, and the same
/// answers moved by the offset when the offset is beyond 32 bits.
#[test]
fn signal64_small_codings() {
    for f in (-8i32..=8).filter(|f| *f != 0) {
        for o in [-37i32, -1, 0, 5, 100] {
            let narrow = Linear::<1>::new(Dec32::from_raw(f), Dec32::from_raw(o)).unwrap();
            let wide =
                Linear64::<1>::new(Dec64::from_raw(f as i64), Dec64::from_raw(o as i64)).unwrap();
            let far =
                Linear64::<1>::new(Dec64::from_raw(f as i64), Dec64::from_raw(o as i64 + FAR))
                    .unwrap();
            let def = SignalDef {
                coding: narrow,
                raw_min: -100,
                raw_max: 250,
                not_available: Some(255),
                error: Some(-50),
            };
            let def64 = |coding| SignalDef64 {
                coding,
                raw_min: -100,
                raw_max: 250,
                not_available: Some(255),
                error: Some(-50),
            };
            let moved = |s: Signal<Dec32<1>>, by: i64| match s {
                Signal::Valid(v) => Signal::Valid(Dec64::<1>::from_raw(v.raw() as i64 + by)),
                Signal::NotAvailable => Signal::NotAvailable,
                Signal::Error => Signal::Error,
                Signal::OutOfRange => Signal::OutOfRange,
            };
            for raw in -512i64..=511 {
                let value = narrow.checked_decode(raw).unwrap().raw() as i64;
                assert_eq!(wide.checked_decode(raw).map(Dec64::raw), Some(value));
                assert_eq!(far.checked_decode(raw).map(Dec64::raw), Some(value + FAR));
                assert_eq!(def64(wide).decode(raw), moved(def.decode(raw), 0));
                assert_eq!(def64(far).decode(raw), moved(def.decode(raw), FAR));
            }
            for v in -4200i32..=4200 {
                for mode in MODES {
                    let x = Dec32::<1>::from_raw(v);
                    let (near, off) = (x.to_dec64(), Dec64::from_raw(v as i64 + FAR));
                    let want = Some(narrow.encode(x, mode));
                    assert_eq!(wide.checked_encode(near, mode), want);
                    assert_eq!(far.checked_encode(off, mode), want);
                    let sent = def.checked_encode(x, mode);
                    assert_eq!(def64(wide).checked_encode(near, mode), sent);
                    assert_eq!(def64(far).checked_encode(off, mode), sent);
                }
            }
        }
    }
}

/// The 64-bit low-pass filter and moving average on the small cases of the
/// tests above: the outputs of the 32-bit filters, and the same outputs
/// moved by a base beyond 32 bits when every sample is moved by it (in the
/// modes that do not read the sign: an even base then moves the rounding
/// with the value).
#[test]
fn filters64_small_samples() {
    let wide = |x: i32, by: i64| Fx64::<8>::from_raw(x as i64 + by);
    let moves = |mode| {
        !matches!(
            mode,
            safenum::Rounding::Trunc | safenum::Rounding::NearestTiesAway
        )
    };
    for shift in 0..=5u32 {
        for y0 in -40..=40 {
            for x in -40..=40 {
                for mode in MODES {
                    let mut narrow = LowPass::<8>::new(shift, Fx32::from_raw(y0), mode).unwrap();
                    let mut near = LowPass64::<8>::new(shift, wide(y0, 0), mode).unwrap();
                    let mut far = LowPass64::<8>::new(shift, wide(y0, FAR), mode).unwrap();
                    for s in [x, x, y0, -x] {
                        let y = narrow.update(Fx32::from_raw(s)).raw();
                        assert_eq!(near.update(wide(s, 0)), wide(y, 0), "{y0} {x} {shift}");
                        let got = far.update(wide(s, FAR));
                        assert!(!moves(mode) || got == wide(y, FAR), "{y0} {x} {shift}");
                    }
                }
            }
        }
    }
    for a in -12..=12 {
        for b in -12..=12 {
            for c in -12..=12 {
                for mode in MODES {
                    let mut two = MovingAverage::<8, 2>::new();
                    let mut three = MovingAverage::<8, 3>::new();
                    let mut near = (
                        MovingAverage64::<8, 2>::new(),
                        MovingAverage64::<8, 3>::new(),
                    );
                    let mut far = (
                        MovingAverage64::<8, 2>::new(),
                        MovingAverage64::<8, 3>::new(),
                    );
                    for x in [a, b, c] {
                        two.update(Fx32::from_raw(x));
                        three.update(Fx32::from_raw(x));
                        near.0.update(wide(x, 0));
                        near.1.update(wide(x, 0));
                        far.0.update(wide(x, FAR));
                        far.1.update(wide(x, FAR));
                        let (q2, q3) = (two.value(mode).unwrap(), three.value(mode).unwrap());
                        assert_eq!(near.0.value(mode), Some(wide(q2.raw(), 0)));
                        assert_eq!(near.1.value(mode), Some(wide(q3.raw(), 0)));
                        if moves(mode) {
                            assert_eq!(far.0.value(mode), Some(wide(q2.raw(), FAR)));
                            assert_eq!(far.1.value(mode), Some(wide(q3.raw(), FAR)));
                        }
                    }
                }
            }
        }
    }
}

/// The 64-bit integrator on the small steps, limits and samples of
/// `integrator_small_cases`: the 32-bit integrator, and the same sums with
/// a step and limits scaled beyond 32 bits.
#[test]
fn integrator64_small_cases() {
    for dt in 1..=6i32 {
        for (min, max) in [(-9, 9), (0, 7), (-7, 0), (-6, 20), (-2, 3), (0, 0)] {
            for bits in [0u32, 2] {
                let narrow = |g: u32| match g {
                    0 => Integrator::<8>::new(
                        Fx32::<0>::from_raw(dt),
                        Fx32::from_raw(min),
                        Fx32::from_raw(max),
                    ),
                    _ => Integrator::<8>::new(
                        Fx32::<2>::from_raw(dt),
                        Fx32::from_raw(min),
                        Fx32::from_raw(max),
                    ),
                };
                // The same step as a 64-bit value; and the same sums with
                // the limits and the step multiplied by 2^40.
                let wide = |scale: i64| {
                    let (lo, hi) = (min as i64 * scale, max as i64 * scale);
                    match bits {
                        0 => Integrator64::<8>::new(
                            Fx64::<0>::from_raw(dt as i64 * scale),
                            Fx64::from_raw(lo),
                            Fx64::from_raw(hi),
                        ),
                        _ => Integrator64::<8>::new(
                            Fx64::<2>::from_raw(dt as i64 * scale),
                            Fx64::from_raw(lo),
                            Fx64::from_raw(hi),
                        ),
                    }
                };
                let (start, near, far) = (narrow(bits), wide(1), wide(FAR));
                assert_eq!(start.is_some(), near.is_some(), "{dt} {min} {max}");
                assert_eq!(start.is_some(), far.is_some(), "{dt} {min} {max}");
                let (Some(start), Some(near), Some(far)) = (start, near, far) else {
                    continue;
                };
                for a in -15..=15 {
                    for b in -15..=15 {
                        let (mut i32s, mut i64s, mut fars) = (start, near, far);
                        for x in [a, b] {
                            i32s.saturating_update(Fx32::from_raw(x));
                            i64s.saturating_update(Fx64::from_raw(x as i64));
                            fars.saturating_update(Fx64::from_raw(x as i64));
                            assert_eq!(i64s.is_saturated(), i32s.is_saturated());
                            assert_eq!(fars.is_saturated(), i32s.is_saturated());
                            for mode in MODES {
                                let q = i32s.value(mode).raw() as i64;
                                assert_eq!(i64s.value(mode).raw(), q, "{dt} {min} {max} {a} {b}");
                                // sum * dt * 2^40 / 2^bits: the same
                                // quotient times 2^40 when it is exact.
                                if bits == 0 {
                                    assert_eq!(fars.value(mode).raw(), q * FAR);
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// The three 64-bit exponentials on every argument for which the result is
/// neither zero nor out of range, with a margin on both sides, in four
/// small formats and every mode.
#[test]
fn exp64_small_formats() {
    fn run(den: u64, name: &str, f: impl Fn(Base, i64, safenum::Rounding) -> Option<i64>) {
        for base in [Base::Two, Base::E, Base::Ten] {
            let (lo, hi) = exp_window_wide(base, den);
            for raw in lo - 40..=hi + 40 {
                let y = exp_ref(base, raw, den, den);
                for mode in MODES {
                    if let Err(e) = check_exp_wide(f(base, raw, mode), &y, mode) {
                        panic!("{name} {base:?} {raw} {mode:?}: {e}");
                    }
                }
            }
        }
    }
    fn fx<const F: u32>() {
        run(1 << F, "Fx64", |base, raw, mode| {
            let x = Fx64::<F>::from_raw(raw);
            match base {
                Base::Two => x.checked_exp2(mode),
                Base::E => x.checked_exp(mode),
                Base::Ten => x.checked_exp10(mode),
            }
            .map(|r| r.raw())
        });
    }
    fn dec<const D: u32>() {
        run(10u64.pow(D), "Dec64", |base, raw, mode| {
            let x = Dec64::<D>::from_raw(raw);
            match base {
                Base::Two => x.checked_exp2(mode),
                Base::E => x.checked_exp(mode),
                Base::Ten => x.checked_exp10(mode),
            }
            .map(|r| r.raw())
        });
    }
    fx::<0>();
    fx::<7>();
    dec::<0>();
    dec::<2>();
}

/// The three 64-bit logarithms of every raw value from 1 to 6,000, in four
/// small formats and every mode.
#[test]
fn log64_small_arguments() {
    fn run(den: u64, name: &str, f: impl Fn(Base, i64, safenum::Rounding) -> Option<i64>) {
        for base in [Base::Two, Base::E, Base::Ten] {
            for raw in 1..=6_000i64 {
                let (neg, y) = log_ref(base, raw as u64, den, den);
                for mode in MODES {
                    let got = f(base, raw, mode);
                    if let Err(e) = check_faithful_wide(got, neg, &y, mode, &log_eta_wide(den)) {
                        panic!("{name} {base:?} {raw} {mode:?}: {e}");
                    }
                }
            }
        }
    }
    fn fx<const F: u32>() {
        run(1 << F, "Fx64", |base, raw, mode| {
            let x = Fx64::<F>::from_raw(raw);
            match base {
                Base::Two => x.checked_log2(mode),
                Base::E => x.checked_ln(mode),
                Base::Ten => x.checked_log10(mode),
            }
            .map(|r| r.raw())
        });
    }
    fn dec<const D: u32>() {
        run(10u64.pow(D), "Dec64", |base, raw, mode| {
            let x = Dec64::<D>::from_raw(raw);
            match base {
                Base::Two => x.checked_log2(mode),
                Base::E => x.checked_ln(mode),
                Base::Ten => x.checked_log10(mode),
            }
            .map(|r| r.raw())
        });
    }
    fx::<0>();
    fx::<7>();
    dec::<0>();
    dec::<2>();
}

/// `checked_text` on every 16-bit raw value of a `Dec32<2>`, a `Dec64<2>`
/// and a `Dec32<0>`, and on every `Fx32<8>` of 16 bits shown with three
/// digits: the bytes of `Display`, and `None` in a buffer one byte short.
#[test]
fn text_bytes_small_values() {
    use std::string::ToString;
    for raw in i16::MIN as i32..=i16::MAX as i32 {
        let mut buf = [0u8; 24];
        let x = Dec32::<2>::from_raw(raw);
        let want = x.to_string();
        assert_eq!(x.checked_text(&mut buf), Some(want.as_bytes()));
        assert_eq!(x.checked_text(&mut buf[..want.len() - 1]), None);

        let wide = Dec64::<2>::from_raw(raw as i64);
        assert_eq!(wide.checked_text(&mut buf), Some(want.as_bytes()));
        assert_eq!(wide.checked_text(&mut buf[..want.len() - 1]), None);

        let int = Dec32::<0>::from_raw(raw);
        let want = int.to_string();
        assert_eq!(int.checked_text(&mut buf), Some(want.as_bytes()));
        assert_eq!(int.checked_text(&mut buf[..want.len() - 1]), None);

        for mode in MODES {
            let shown = Fx32::<8>::from_raw(raw).display::<3>(mode);
            let want = shown.to_string();
            assert_eq!(shown.checked_text(&mut buf), Some(want.as_bytes()));
            assert_eq!(shown.checked_text(&mut buf[..want.len() - 1]), None);
        }
    }
}

/// Every small base with every small integer exponent on the 64-bit types,
/// in four small formats.
#[test]
fn powi64_small_arguments() {
    fn fx<const F: u32>() {
        for raw in -120..=120 {
            for n in -24..=24 {
                let spec = powi_spec_wide(raw, n as i64, 1 << F);
                for mode in MODES {
                    let got = Fx64::<F>::from_raw(raw).checked_powi(n, mode);
                    if let Err(e) = spec.check(got.map(|r| r.raw()), mode) {
                        panic!("Fx64<{F}> {raw}^{n} {mode:?}: {e}");
                    }
                }
            }
        }
    }
    fn dec<const D: u32>() {
        for raw in -120..=120 {
            for n in -24..=24 {
                let spec = powi_spec_wide(raw, n as i64, 10u64.pow(D));
                for mode in MODES {
                    let got = Dec64::<D>::from_raw(raw).checked_powi(n, mode);
                    if let Err(e) = spec.check(got.map(|r| r.raw()), mode) {
                        panic!("Dec64<{D}> {raw}^{n} {mode:?}: {e}");
                    }
                }
            }
        }
    }
    fx::<0>();
    fx::<5>();
    dec::<0>();
    dec::<1>();
}

/// Every small base with every small exponent on the 64-bit types,
/// fractional ones included, in four small formats.
#[test]
fn pow64_small_arguments() {
    fn fx<const F: u32>() {
        for raw in -8..=130 {
            for exp in -70..=70 {
                let spec = pow_spec_wide(raw, exp, 1 << F);
                for mode in MODES {
                    let got = Fx64::<F>::from_raw(raw).checked_pow(Fx64::from_raw(exp), mode);
                    if let Err(e) = spec.check(got.map(|r| r.raw()), mode) {
                        panic!("Fx64<{F}> {raw}^{exp} {mode:?}: {e}");
                    }
                }
            }
        }
    }
    fn dec<const D: u32>() {
        for raw in -8..=130 {
            for exp in -70..=70 {
                let spec = pow_spec_wide(raw, exp, 10u64.pow(D));
                for mode in MODES {
                    let got = Dec64::<D>::from_raw(raw).checked_pow(Dec64::from_raw(exp), mode);
                    if let Err(e) = spec.check(got.map(|r| r.raw()), mode) {
                        panic!("Dec64<{D}> {raw}^{exp} {mode:?}: {e}");
                    }
                }
            }
        }
    }
    fx::<3>();
    fx::<5>();
    dec::<1>();
    dec::<2>();
}
