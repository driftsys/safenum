//! Full enumeration on small ranges: validates the algorithm, including
//! every sign combination and every tie, before trusting it on 64 bits.

mod common;
use common::{MODES, exact_round, is_rounded_quotient, sat};
use safenum::{Dec32, Fx32, div_round};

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
        assert_eq!(div_round(0, i64::MIN, mode), None);
        assert_eq!(div_round(i64::MIN, 1, mode), Some(i64::MIN));
        assert_eq!(div_round(i64::MAX, 1, mode), Some(i64::MAX));
        for (n, d) in [
            (i64::MAX, 2),
            (i64::MIN, 2),
            (i64::MAX, i64::MAX),
            (i64::MIN, i64::MAX),
            (i64::MAX - 1, i64::MAX),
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
/// Q8.24 (|value| < 128) and all sixteen pairs of modes: the identity
/// whenever the way back rounds to nearest, and never more than one step
/// off otherwise.
#[test]
fn dec2_fx24_roundtrip() {
    use safenum::Rounding::{NearestTiesAway, NearestTiesEven};
    for raw in -12_800i32..=12_799 {
        for there in MODES {
            for back in MODES {
                let fx: Fx32<24> = Dec32::<2>::from_raw(raw).to_fx(there);
                let got: Dec32<2> = fx.to_dec(back);
                if matches!(back, NearestTiesAway | NearestTiesEven) {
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
            let got: Fx32<8> = Dec32::<1>::from_raw(raw).to_fx(mode);
            let want = sat(exact_round((raw as i128) << 8, 10, mode));
            assert_eq!(got.raw() as i128, want);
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
            let dec: Dec32<1> = x.to_dec(mode);
            assert_eq!(
                dec.raw() as i128,
                exact_round((raw as i128) * 10, 256, mode)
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
