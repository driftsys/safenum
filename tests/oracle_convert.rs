//! proptest against an exact i128 computation: every result must equal the
//! mathematically rounded value (saturated where the operation saturates).
//!
//! This file: the conversions between the two bases and the changes of scale.

mod common;
#[path = "common/strategy.rs"]
mod strategy;
use common::{display_ref, exact_round, fit, parse_ref, sat};
use proptest::prelude::*;
use safenum::{Dec32, Fx32, Rounding};
use strategy::*;

macro_rules! conversions {
    ($name:ident, $d:literal, $f:literal) => {
        mod $name {
            use super::*;
            proptest! {
                #[test]
                fn to_fx(r in raw(), m in mode()) {
                    let got: Fx32<$f> = Dec32::<$d>::from_raw(r).saturating_to_fx(m);
                    let want = sat(exact_round((r as i128) << $f, 10i128.pow($d), m));
                    prop_assert_eq!(got.raw() as i128, want);
                }

                #[test]
                fn to_dec(r in raw(), m in mode()) {
                    let got: Dec32<$d> = Fx32::<$f>::from_raw(r).saturating_to_dec(m);
                    let want = sat(exact_round((r as i128) * 10i128.pow($d), 1i128 << $f, m));
                    prop_assert_eq!(got.raw() as i128, want);
                }

                #[test]
                fn checked_to_fx(r in raw(), m in mode()) {
                    let got: Option<Fx32<$f>> = Dec32::<$d>::from_raw(r).checked_to_fx(m);
                    let want = exact_round((r as i128) << $f, 10i128.pow($d), m);
                    prop_assert_eq!(got.map(|x| x.raw() as i128), fit(want));
                }

                #[test]
                fn checked_to_dec(r in raw(), m in mode()) {
                    let got: Option<Dec32<$d>> = Fx32::<$f>::from_raw(r).checked_to_dec(m);
                    let want = exact_round((r as i128) * 10i128.pow($d), 1i128 << $f, m);
                    prop_assert_eq!(got.map(|x| x.raw() as i128), fit(want));
                }

                #[test]
                fn fx_mul_int(r in raw(), k in raw()) {
                    let got = Fx32::<$f>::from_raw(r).checked_mul_int(k).map(|v| v.raw() as i128);
                    prop_assert_eq!(got, fit((r as i128) * (k as i128)));
                }

                #[test]
                fn fx_euclid(a in raw(), b in raw()) {
                    let (x, y) = (Fx32::<$f>::from_raw(a), Fx32::<$f>::from_raw(b));
                    let (q, r) = (x.checked_div_euclid(y), x.checked_rem_euclid(y));
                    if b == 0 {
                        prop_assert_eq!((q, r), (None, None));
                    } else {
                        // The definition, in 128 bits: the one pair with
                        // a = q * b + r and 0 <= r < |b|.
                        let (wq, wr) = ((a as i128).div_euclid(b as i128), (a as i128).rem_euclid(b as i128));
                        prop_assert_eq!(q.map(|v| v as i128), (wq == sat(wq)).then_some(wq));
                        prop_assert_eq!(r.map(|v| v.raw() as i128), Some(wr));
                        prop_assert!(0 <= wr && wr < (b as i128).abs() && wq * b as i128 + wr == a as i128);
                    }
                }

                #[test]
                fn fx_div_int(r in raw(), k in raw(), m in mode()) {
                    let got = Fx32::<$f>::from_raw(r).checked_div_int(k, m).map(|v| v.raw() as i128);
                    if k == 0 {
                        prop_assert_eq!(got, None);
                    } else {
                        prop_assert_eq!(got, fit(exact_round(r as i128, k as i128, m)));
                    }
                }

                #[test]
                fn parse_display(r in raw()) {
                    let x = Dec32::<$d>::from_raw(r);
                    prop_assert_eq!(x.to_string().parse(), Ok(x));
                    prop_assert_eq!(Dec32::<$d>::parse(&x.to_string()), Ok(x));
                }

                /// The product at one scale: the exact product over
                /// `10^D`, rounded once, then checked or clamped; the same
                /// value as the product into a named format.
                #[test]
                fn dec_mul(a in raw(), b in raw(), m in mode()) {
                    let (x, y) = (Dec32::<$d>::from_raw(a), Dec32::<$d>::from_raw(b));
                    let want = exact_round((a as i128) * (b as i128), 10i128.pow($d), m);
                    let checked = x.checked_mul(y, m);
                    prop_assert_eq!(checked.map(|v| v.raw() as i128), (want == sat(want)).then_some(want));
                    prop_assert_eq!(x.saturating_mul(y, m).raw() as i128, sat(want));
                    prop_assert_eq!(checked, x.checked_mul_to::<$d, $d>(y, m));
                    prop_assert_eq!(checked, y.checked_mul(x, m));
                }

                /// The text under 64 format specifications, against an
                /// independent writing with strings.
                #[test]
                fn display_flags(r in raw(), w in 0usize..30, p in 0usize..14) {
                    let x = Dec32::<$d>::from_raw(r);
                    for (flags, text) in flag_texts!(x, w, p) {
                        prop_assert_eq!(&text, &display_ref(r as i128, $d, flags), "{:?}", flags);
                    }
                }

                /// `Debug` names the digits and holds the exact value: an
                /// independent reader gets the raw integer back from it.
                #[test]
                fn debug(r in raw()) {
                    let x = Dec32::<$d>::from_raw(r);
                    let text = format!("{x:?}");
                    let value = text
                        .strip_prefix(concat!("Dec32<", $d, ">("))
                        .and_then(|rest| rest.strip_suffix(')'));
                    prop_assert_eq!(value.map(|v| parse_ref(v, $d)), Some(Ok(r as i128)), "{}", text);
                    let pretty = format!("{x:#?}");
                    let value = pretty
                        .strip_prefix(concat!("Dec32<", $d, ">(\n    "))
                        .and_then(|rest| rest.strip_suffix(",\n)"));
                    prop_assert_eq!(value.map(|v| parse_ref(v, $d)), Some(Ok(r as i128)), "{}", pretty);
                    // The raw integer of a binary value, with its format.
                    let y = Fx32::<$f>::from_raw(r);
                    let text = format!("{y:?}");
                    let value = text
                        .strip_prefix(concat!("Fx32<", $f, ">(raw "))
                        .and_then(|rest| rest.strip_suffix(')'));
                    prop_assert_eq!(value.map(str::parse::<i32>), Some(Ok(r)), "{}", text);
                    let pretty = format!("{y:#?}");
                    let value = pretty
                        .strip_prefix(concat!("Fx32<", $f, ">(\n    raw "))
                        .and_then(|rest| rest.strip_suffix(",\n)"));
                    prop_assert_eq!(value.map(str::parse::<i32>), Some(Ok(r)), "{}", pretty);
                }

                #[test]
                fn to_fx_monotonic(a in raw(), b in raw(), m in mode()) {
                    let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
                    let x: Fx32<$f> = Dec32::<$d>::from_raw(lo).saturating_to_fx(m);
                    let y: Fx32<$f> = Dec32::<$d>::from_raw(hi).saturating_to_fx(m);
                    prop_assert!(x <= y);
                }

                #[test]
                fn mul(a in raw(), b in raw(), m in mode()) {
                    let got = Fx32::<$f>::from_raw(a).saturating_mul(Fx32::from_raw(b), m);
                    let want = sat(exact_round((a as i128) * (b as i128), 1i128 << $f, m));
                    prop_assert_eq!(got.raw() as i128, want);
                }

                #[test]
                fn checked_mul(a in raw(), b in raw(), m in mode()) {
                    let got = Fx32::<$f>::from_raw(a).checked_mul(Fx32::from_raw(b), m);
                    let want = exact_round((a as i128) * (b as i128), 1i128 << $f, m);
                    prop_assert_eq!(got.map(|x| x.raw() as i128), (want == sat(want)).then_some(want));
                }

                #[test]
                fn fx_from_int(i in raw()) {
                    let want = (i as i128) << $f;
                    let got = Fx32::<$f>::checked_from_int(i).map(|v| v.raw() as i128);
                    prop_assert_eq!(got, (want == sat(want)).then_some(want));
                }

                #[test]
                fn fx_round_to_int(r in raw(), m in mode()) {
                    let got = Fx32::<$f>::from_raw(r).round_to_int(m);
                    prop_assert_eq!(got as i128, exact_round(r as i128, 1i128 << $f, m));
                }

                #[test]
                fn fx_fract(r in raw()) {
                    let x = Fx32::<$f>::from_raw(r);
                    // Rust's `%` keeps the sign of the dividend: the remainder
                    // of the division towards zero.
                    prop_assert_eq!(x.fract().raw() as i128, r as i128 % (1i128 << $f));
                    let whole = x.round_to_int(Rounding::Trunc) as i128;
                    prop_assert_eq!((whole << $f) + x.fract().raw() as i128, r as i128);
                }

                #[test]
                fn div(a in raw(), b in raw(), m in mode()) {
                    let got = Fx32::<$f>::from_raw(a).checked_div(Fx32::from_raw(b), m);
                    if b == 0 {
                        prop_assert_eq!(got, None);
                    } else {
                        let want = exact_round((a as i128) << $f, b as i128, m);
                        if want == sat(want) {
                            prop_assert_eq!(got.map(|x| x.raw() as i128), Some(want));
                        } else {
                            prop_assert_eq!(got, None);
                        }
                    }
                }

                #[test]
                fn from_int(i in raw()) {
                    let want = (i as i128) * 10i128.pow($d);
                    let got = Dec32::<$d>::checked_from_int(i).map(|v| v.raw() as i128);
                    prop_assert_eq!(got, (want == sat(want)).then_some(want));
                }

                #[test]
                fn mul_int(r in raw(), k in raw()) {
                    let want = (r as i128) * (k as i128);
                    let got = Dec32::<$d>::from_raw(r).checked_mul_int(k).map(|v| v.raw() as i128);
                    prop_assert_eq!(got, (want == sat(want)).then_some(want));
                }

                #[test]
                fn euclid(a in raw(), b in raw()) {
                    let (x, y) = (Dec32::<$d>::from_raw(a), Dec32::<$d>::from_raw(b));
                    let (q, r) = (x.checked_div_euclid(y), x.checked_rem_euclid(y));
                    if b == 0 {
                        prop_assert_eq!((q, r), (None, None));
                    } else {
                        // The definition, in 128 bits: the one pair with
                        // a = q * b + r and 0 <= r < |b|.
                        let (wq, wr) = ((a as i128).div_euclid(b as i128), (a as i128).rem_euclid(b as i128));
                        prop_assert_eq!(q.map(|v| v as i128), (wq == sat(wq)).then_some(wq));
                        prop_assert_eq!(r.map(|v| v.raw() as i128), Some(wr));
                        prop_assert!(0 <= wr && wr < (b as i128).abs() && wq * b as i128 + wr == a as i128);
                    }
                }

                #[test]
                fn div_int(r in raw(), k in raw(), m in mode()) {
                    let got = Dec32::<$d>::from_raw(r).checked_div_int(k, m).map(|v| v.raw() as i128);
                    if k == 0 {
                        prop_assert_eq!(got, None);
                    } else {
                        let want = exact_round(r as i128, k as i128, m);
                        prop_assert_eq!(got, (want == sat(want)).then_some(want));
                    }
                }

                #[test]
                fn display(r in raw()) {
                    let text = Dec32::<$d>::from_raw(r).to_string();
                    // Independent check: removing the point gives the raw
                    // integer back, and the point sits D digits from the end.
                    let digits: String = text.chars().filter(|c| *c != '.').collect();
                    prop_assert_eq!(digits.parse::<i128>().ok(), Some(r as i128));
                    match text.find('.') {
                        Some(i) => {
                            prop_assert_eq!(text.len() - i - 1, $d as usize);
                            prop_assert!(i > usize::from(r < 0), "an integer digit precedes the point");
                        }
                        None => prop_assert_eq!($d, 0),
                    }
                    prop_assert_eq!(text.starts_with('-'), r < 0);
                }

                #[test]
                fn round_to_int(r in raw(), m in mode()) {
                    let got = Dec32::<$d>::from_raw(r).round_to_int(m);
                    prop_assert_eq!(got as i128, exact_round(r as i128, 10i128.pow($d), m));
                }

                #[test]
                fn fract(r in raw()) {
                    let x = Dec32::<$d>::from_raw(r);
                    prop_assert_eq!(x.fract().raw() as i128, r as i128 % 10i128.pow($d));
                    let whole = x.round_to_int(Rounding::Trunc) as i128;
                    prop_assert_eq!(whole * 10i128.pow($d) + x.fract().raw() as i128, r as i128);
                }
            }
        }
    };
}

// The working pair (Dec32<2>, Fx32<24>), the general default, and the extremes
// of the allowed parameter ranges.
conversions!(dec2_fx24, 2, 24);

conversions!(dec2_fx16, 2, 16);

conversions!(dec3_fx8, 3, 8);

conversions!(dec0_fx0, 0, 0);

conversions!(dec9_fx30, 9, 30);

macro_rules! rescale {
    ($name:ident, $from:literal, $to:literal) => {
        proptest! {
            #[test]
            fn $name(r in raw(), m in mode()) {
                let got: Option<Dec32<$to>> = Dec32::<$from>::from_raw(r).checked_rescale(m);
                let got = got.map(|v| v.raw() as i128);
                let (from, to): (u32, u32) = ($from, $to);
                let want = if to >= from {
                    (r as i128) * 10i128.pow(to - from)
                } else {
                    exact_round(r as i128, 10i128.pow(from - to), m)
                };
                prop_assert_eq!(got, (want == sat(want)).then_some(want));
            }
        }
    };
}

rescale!(rescale_2_to_2, 2u32, 2u32);

rescale!(rescale_2_to_4, 2u32, 4u32);

rescale!(rescale_4_to_2, 4u32, 2u32);

rescale!(rescale_0_to_9, 0u32, 9u32);

rescale!(rescale_9_to_0, 9u32, 0u32);

rescale!(rescale_3_to_1, 3u32, 1u32);

macro_rules! fx_rescale {
    ($name:ident, $from:literal, $to:literal) => {
        proptest! {
            #[test]
            fn $name(r in raw(), m in mode()) {
                let got: Option<Fx32<$to>> = Fx32::<$from>::from_raw(r).checked_rescale(m);
                let got = got.map(|v| v.raw() as i128);
                let (from, to): (u32, u32) = ($from, $to);
                let want = if to >= from {
                    (r as i128) << (to - from)
                } else {
                    exact_round(r as i128, 1i128 << (from - to), m)
                };
                prop_assert_eq!(got, (want == sat(want)).then_some(want));
            }
        }
    };
}

fx_rescale!(fx_rescale_16_to_16, 16u32, 16u32);

fx_rescale!(fx_rescale_16_to_24, 16u32, 24u32);

fx_rescale!(fx_rescale_24_to_16, 24u32, 16u32);

fx_rescale!(fx_rescale_0_to_30, 0u32, 30u32);

fx_rescale!(fx_rescale_30_to_0, 30u32, 0u32);

fx_rescale!(fx_rescale_1_to_0, 1u32, 0u32);
