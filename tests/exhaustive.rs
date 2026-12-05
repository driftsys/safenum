//! Full enumeration on small ranges: validates the algorithm, including
//! every sign combination and every tie, before trusting it on 64 bits.

mod common;
use common::{MODES, exact_round, is_rounded_quotient, sat};
use safenum::{Dec32, Fx, div_round};

#[test]
fn div_round_small_range() {
    for n in -400i64..=400 {
        for d in -41i64..=41 {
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

/// Dec32<2> -> Fx<24> -> Dec32<2> is the identity on the whole non-saturating
/// range of Q8.24 (|value| < 128), for both nearest modes.
#[test]
fn dec2_fx24_roundtrip_identity() {
    use safenum::Rounding::{NearestTiesAway, NearestTiesEven};
    for raw in -12_800i32..=12_799 {
        for mode in [NearestTiesAway, NearestTiesEven] {
            let fx: Fx<24> = Dec32::<2>::from_raw(raw).to_fx(mode);
            let back: Dec32<2> = fx.to_dec(mode);
            assert_eq!(back.raw(), raw, "{mode:?}");
        }
    }
}

/// Every Dec32<1> in a 16-bit window against the oracle, all modes.
#[test]
fn dec1_to_fx8_window() {
    for raw in i16::MIN as i32..=i16::MAX as i32 {
        for mode in MODES {
            let got: Fx<8> = Dec32::<1>::from_raw(raw).to_fx(mode);
            let want = sat(exact_round((raw as i128) << 8, 10, mode));
            assert_eq!(got.raw() as i128, want);
        }
    }
}
