//! proptest against an exact i128 computation: every result must equal the
//! mathematically rounded value (saturated where the operation saturates).
//!
//! This file: the arithmetic, the conversions, the roots and interpolation of the 64-bit types.

mod common;
#[path = "common/strategy.rs"]
mod strategy;
use common::wide::{FAR, U256, exact_round_256, is_rounded_sqrt_256, sqrt_ref_256};
use common::{
    display_ref, exact_round, exact_round_wide, fit, fit64, interp_ref_wide,
    is_rounded_quotient_wide, parse_ref64, sat64,
};
use proptest::prelude::*;
use safenum::{Dec32, Dec64, Fx32, Fx64, Rounding};
use strategy::*;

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
                /// `Debug` names the fractional bits and holds the raw
                /// integer: an independent reader gets it back.
                #[test]
                fn debug(a in raw64()) {
                    let x = T::from_raw(a);
                    let text = format!("{x:?}");
                    let value = text
                        .strip_prefix(concat!("Fx64<", $f, ">(raw "))
                        .and_then(|rest| rest.strip_suffix(')'));
                    prop_assert_eq!(value.map(str::parse::<i64>), Some(Ok(a)), "{}", text);
                    let pretty = format!("{x:#?}");
                    let value = pretty
                        .strip_prefix(concat!("Fx64<", $f, ">(\n    raw "))
                        .and_then(|rest| rest.strip_suffix(",\n)"));
                    prop_assert_eq!(value.map(str::parse::<i64>), Some(Ok(a)), "{}", pretty);
                }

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
                /// `Debug` names the digits and holds the exact value: an
                /// independent reader gets the raw integer back from it.
                #[test]
                fn debug(a in raw64()) {
                    let x = T::from_raw(a);
                    let text = format!("{x:?}");
                    let value = text
                        .strip_prefix(concat!("Dec64<", $d, ">("))
                        .and_then(|rest| rest.strip_suffix(')'));
                    prop_assert_eq!(value.map(|v| parse_ref64(v, $d)), Some(Ok(a as i128)), "{}", text);
                    let pretty = format!("{x:#?}");
                    let value = pretty
                        .strip_prefix(concat!("Dec64<", $d, ">(\n    "))
                        .and_then(|rest| rest.strip_suffix(",\n)"));
                    prop_assert_eq!(value.map(|v| parse_ref64(v, $d)), Some(Ok(a as i128)), "{}", pretty);
                }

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
                // `Debug` is that text under the name with its digits.
                prop_assert_eq!(
                    format!("{shown:?}"),
                    format!(concat!("FxDisplay64<", $digits, ">({})"), text)
                );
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
