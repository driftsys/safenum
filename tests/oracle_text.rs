//! proptest against an exact i128 computation: every result must equal the
//! mathematically rounded value (saturated where the operation saturates).
//!
//! This file: decimal text: display, parsing and the byte buffer.

mod common;
#[path = "common/strategy.rs"]
mod strategy;
use common::{
    binary_text, check_text, decimal_text_ref, display_ref, exact_round, exact_round_wide, fit,
    fit64, fx32_parse_ref, fx64_parse_ref, parse_ref,
};
use proptest::prelude::*;
use safenum::{Dec32, Dec64, Fx32, Fx64, FxDisplay, Rounding};
use strategy::*;

macro_rules! fx_display {
    ($name:ident, $f:literal, $digits:literal) => {
        proptest! {
            #[test]
            fn $name(r in raw(), m in mode()) {
                let shown = Fx32::<$f>::from_raw(r).display::<$digits>(m);
                let want = exact_round((r as i128) * 10i128.pow($digits), 1i128 << $f, m);
                prop_assert_eq!(shown.scaled() as i128, want);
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
                // Reading the text as a decimal gives the same number.
                if let Ok(back) = text.parse::<Dec32<$digits>>() {
                    prop_assert_eq!(back.raw() as i128, want);
                } else {
                    prop_assert!(fit(want).is_none());
                }
                // The flags place the rounded value and do not round again.
                let (w, p) = ((r.unsigned_abs() % 28) as usize, (r.unsigned_abs() % 13) as usize);
                for (flags, text) in flag_texts!(shown, w, p) {
                    prop_assert_eq!(&text, &display_ref(want, $digits, flags), "{:?}", flags);
                }
            }
        }
    };
}

fx_display!(fx_display_16_4, 16u32, 4u32);

fx_display!(fx_display_24_9, 24u32, 9u32);

fx_display!(fx_display_30_9, 30u32, 9u32);

fx_display!(fx_display_30_0, 30u32, 0u32);

fx_display!(fx_display_0_0, 0u32, 0u32);

fx_display!(fx_display_0_9, 0u32, 9u32);

fx_display!(fx_display_1_0, 1u32, 0u32);

fx_display!(fx_display_8_8, 8u32, 8u32);

fx_display!(fx_display_3_1, 3u32, 1u32);

macro_rules! parse {
    ($name:ident, $d:literal) => {
        proptest! {
            #[test]
            fn $name(text in prop_oneof![
                // Mostly well formed, sometimes too long or out of range.
                "-?[0-9]{1,12}(\\.[0-9]{0,11})?",
                // Around the range limits of every format.
                "-?0{0,3}214748[0-9]{0,5}(\\.[0-9]{0,10})?",
                // Anything made of the alphabet, mostly malformed.
                "[-+0-9. e]{0,8}",
            ]) {
                let got = Dec32::<$d>::parse(&text).map(|x| x.raw() as i128);
                prop_assert_eq!(got, parse_ref(&text, $d), "{:?}", text);
                prop_assert_eq!(text.parse::<Dec32<$d>>().map(|x| x.raw() as i128), got);
            }
        }
    };
}

/// Decimal text into a binary value: the exact value of the text rounded
/// once, against big integers; a tie written out exactly and the texts next
/// to it, against the rounding of a half; the exact text of a value, read
/// back in every mode.
macro_rules! fx_parse {
    ($name:ident, $f:literal) => {
        mod $name {
            use super::*;
            proptest! {
                #[test]
                fn any_text(text in prop_oneof![
                    // Well formed, with many more digits than the format holds.
                    "-?[0-9]{1,6}(\\.[0-9]{0,40})?",
                    // Around the ends of the range of every format.
                    "-?(1|2|127|128|32767|32768|2147483647|2147483648)(\\.[0-9]{0,12})?",
                    "-?(1|32767|2147483647)\\.9{1,40}[0-9]{0,2}",
                    // Anything made of the alphabet, mostly malformed.
                    "[-+0-9. e]{0,8}",
                ], m in mode()) {
                    let got = Fx32::<$f>::parse(&text, m).map(|x| x.raw() as i128);
                    prop_assert_eq!(got, fx32_parse_ref(&text, $f, m), "{:?} {:?}", text, m);
                }

                #[test]
                fn ties(r in raw(), tail in "(|0{1,30}|0{0,30}[1-9]|[0-9]{1,6})", m in mode()) {
                    // (2r + 1) / 2^(F+1) lies half way between r and r + 1.
                    let tie = binary_text(2 * r as i128 + 1, $f + 1);
                    let exact = fit(exact_round(2 * r as i128 + 1, 2, m));
                    let got = Fx32::<$f>::parse(&tie, m).map(|x| x.raw() as i128);
                    prop_assert_eq!(got.ok(), exact, "{:?} {:?}", tie, m);
                    // More digits after the tie: still a tie, or just above.
                    let text = format!("{tie}{tail}");
                    let got = Fx32::<$f>::parse(&text, m).map(|x| x.raw() as i128);
                    prop_assert_eq!(got, fx32_parse_ref(&text, $f, m), "{:?} {:?}", text, m);
                    if tail.bytes().any(|b| b != b'0') {
                        // Above the tie in magnitude: the nearest modes agree.
                        let away = if r >= 0 { r as i128 + 1 } else { r as i128 };
                        if !matches!(m, Rounding::Floor | Rounding::Ceil | Rounding::Trunc) {
                            prop_assert_eq!(got.ok(), fit(away), "{:?} {:?}", text, m);
                        }
                    }
                }

                #[test]
                fn exact_text(r in raw(), zeros in 0usize..20, m in mode()) {
                    let x = Fx32::<$f>::from_raw(r);
                    let text = binary_text(r as i128, $f);
                    prop_assert_eq!(Fx32::parse(&text, m), Ok(x), "{:?}", text);
                    if text.contains('.') {
                        let longer = format!("{text}{}", "0".repeat(zeros));
                        prop_assert_eq!(Fx32::parse(&longer, m), Ok(x), "{:?}", longer);
                    }
                }
            }
        }
    };
}

fx_parse!(fx_parse_0, 0u32);

fx_parse!(fx_parse_1, 1u32);

fx_parse!(fx_parse_8, 8u32);

fx_parse!(fx_parse_16, 16u32);

fx_parse!(fx_parse_24, 24u32);

fx_parse!(fx_parse_30, 30u32);

macro_rules! fx64_parse {
    ($name:ident, $f:literal) => {
        mod $name {
            use super::*;
            proptest! {
                #[test]
                fn any_text(text in prop_oneof![
                    "-?[0-9]{1,20}(\\.[0-9]{0,70})?",
                    "-?(1|2|2147483647|2147483648|9223372036854775807|9223372036854775808)(\\.[0-9]{0,24})?",
                    "-?(1|2147483647|9223372036854775807)\\.9{1,70}[0-9]{0,2}",
                    "[-+0-9. e]{0,8}",
                ], m in mode()) {
                    let got = Fx64::<$f>::parse(&text, m).map(|x| x.raw() as i128);
                    prop_assert_eq!(got, fx64_parse_ref(&text, $f, m), "{:?} {:?}", text, m);
                }

                #[test]
                fn ties(r in raw64(), tail in "(|0{1,30}|0{0,30}[1-9]|[0-9]{1,6})", m in mode()) {
                    let tie = binary_text(2 * r as i128 + 1, $f + 1);
                    let exact = fit64(exact_round_wide(2 * r as i128 + 1, 2, m));
                    let got = Fx64::<$f>::parse(&tie, m).map(|x| x.raw() as i128);
                    prop_assert_eq!(got.ok(), exact, "{:?} {:?}", tie, m);
                    let text = format!("{tie}{tail}");
                    let got = Fx64::<$f>::parse(&text, m).map(|x| x.raw() as i128);
                    prop_assert_eq!(got, fx64_parse_ref(&text, $f, m), "{:?} {:?}", text, m);
                }

                #[test]
                fn exact_text(r in raw64(), m in mode()) {
                    let x = Fx64::<$f>::from_raw(r);
                    let text = binary_text(r as i128, $f);
                    prop_assert_eq!(Fx64::parse(&text, m), Ok(x), "{:?}", text);
                }
            }
        }
    };
}

fx64_parse!(fx64_parse_0, 0u32);

fx64_parse!(fx64_parse_1, 1u32);

fx64_parse!(fx64_parse_32, 32u32);

fx64_parse!(fx64_parse_48, 48u32);

fx64_parse!(fx64_parse_62, 62u32);

proptest! {
    /// The text of `display` with at least as many digits as fractional
    /// bits is read back to the same value, whatever the two modes.
    #[test]
    fn fx_parse_reads_display_back(r in raw(), shown in mode(), read in mode()) {
        let x = Fx32::<9>::from_raw(r);
        prop_assert_eq!(Fx32::parse(&x.display::<9>(shown).to_string(), read), Ok(x));
        let x = Fx32::<4>::from_raw(r);
        prop_assert_eq!(Fx32::parse(&x.display::<4>(shown).to_string(), read), Ok(x));
        prop_assert_eq!(Fx32::parse(&x.display::<9>(shown).to_string(), read), Ok(x));
        let x = Fx32::<0>::from_raw(r);
        prop_assert_eq!(Fx32::parse(&x.display::<0>(shown).to_string(), read), Ok(x));
        // With fewer digits than bits the text is rounded: reading it gives
        // the rounding of that text, which the reference computes.
        let y = Fx32::<16>::from_raw(r);
        let text = y.display::<4>(shown).to_string();
        let got = Fx32::<16>::parse(&text, read).map(|v| v.raw() as i128);
        prop_assert_eq!(got, fx32_parse_ref(&text, 16, read));
    }
}

parse!(parse_0, 0u32);

parse!(parse_2, 2u32);

parse!(parse_4, 4u32);

parse!(parse_9, 9u32);

/// `checked_text` against a text built digit by digit, and against
/// `Display`: the same bytes, `None` for every shorter buffer, nothing
/// written beyond the text.
macro_rules! text_bytes {
    ($name:ident, $d:literal, $digits:literal, $f:literal) => {
        mod $name {
            use super::*;

            proptest! {
                #[test]
                fn dec32(r in raw()) {
                    let x = Dec32::<$d>::from_raw(r);
                    let want = decimal_text_ref(r as i128, $d);
                    prop_assert_eq!(&x.to_string(), &want);
                    check_text(&want, Dec32::<$d>::TEXT_LEN, |buf| x.checked_text(buf));
                }

                #[test]
                fn dec64(r in raw64()) {
                    let x = Dec64::<$d>::from_raw(r);
                    let want = decimal_text_ref(r as i128, $d);
                    prop_assert_eq!(&x.to_string(), &want);
                    check_text(&want, Dec64::<$d>::TEXT_LEN, |buf| x.checked_text(buf));
                }

                #[test]
                fn fx_display(r in raw(), m in mode()) {
                    let shown = Fx32::<$f>::from_raw(r).display::<$digits>(m);
                    let want = decimal_text_ref(shown.scaled() as i128, $digits);
                    prop_assert_eq!(&shown.to_string(), &want);
                    check_text(&want, FxDisplay::<$digits>::TEXT_LEN, |buf| shown.checked_text(buf));
                }
            }
        }
    };
}

text_bytes!(text_bytes_0, 0u32, 0u32, 0u32);

text_bytes!(text_bytes_1, 1u32, 9u32, 0u32);

text_bytes!(text_bytes_2, 2u32, 4u32, 16u32);

text_bytes!(text_bytes_9, 9u32, 9u32, 30u32);

/// The digits that only a 64-bit decimal has.
macro_rules! text_bytes_wide {
    ($name:ident, $d:literal) => {
        proptest! {
            #[test]
            fn $name(r in raw64()) {
                let x = Dec64::<$d>::from_raw(r);
                let want = decimal_text_ref(r as i128, $d);
                prop_assert_eq!(&x.to_string(), &want);
                check_text(&want, Dec64::<$d>::TEXT_LEN, |buf| x.checked_text(buf));
            }
        }
    };
}

text_bytes_wide!(text_bytes_wide_10, 10u32);

text_bytes_wide!(text_bytes_wide_18, 18u32);
