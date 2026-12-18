//! Parameter-grid sweep with a second, independent i128 reference.
//!
//! The oracle tests (`oracle_*.rs`) sample a few parameter pairs deeply; the grid tests (`grid_*.rs`) cover every
//! `D`, every `F`, and the extreme combinations of the two- and
//! three-parameter operations, on a grid of edge values (around every power
//! of two and of ten, and both ends of the range) plus pseudo-random values.
//! It also asserts the documented error bounds, saturation direction and
//! monotonicity for every sample.
//!
//! This file: decimal text: display, parsing and the byte buffer.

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
use safenum::{Dec32, Dec64, Fx32, Fx64, FxDisplay, Rounding};
use shared::*;

/// The exact decimal text of `raw * 2^-f`: a binary fraction of `f` bits
/// has `f` decimal digits, found one at a time. Written here a second
/// time, apart from the oracle's.
fn binary_text(raw: i128, f: u32) -> String {
    let (mag, mut text) = (raw.unsigned_abs(), String::new());
    if raw < 0 {
        text.push('-');
    }
    text.push_str(&(mag >> f).to_string());
    let mut rem = mag & ((1u128 << f) - 1);
    for i in 0..f {
        if i == 0 {
            text.push('.');
        }
        rem *= 10;
        text.push_str(&(rem >> f).to_string());
        rem &= (1u128 << f) - 1;
    }
    text
}

/// Decimal text into `Fx32<F>`: the exact text of a value is read back in
/// every mode; the text of a decimal with `D` digits gives the rounded
/// quotient of the definition; a tie written out exactly goes where the
/// mode sends a half.
fn fx_parse_chk<const F: u32>() {
    let s = singles(F as u64 * 131 + 7);
    for (k, &r) in s.iter().enumerate() {
        let x = Fx32::<F>::from_raw(r);
        let exact = binary_text(r as i128, F);
        let tie = binary_text(2 * r as i128 + 1, F + 1);
        // A decimal with D digits, as Dec32 writes it.
        let d = (k % 10) as u32;
        let text = disp(r, d);
        for m in MODES {
            assert_eq!(Fx32::<F>::parse(&exact, m), Ok(x), "F={F} {exact} {m:?}");
            let want = rnd(2 * r as i128 + 1, 2, m);
            assert_eq!(
                Fx32::<F>::parse(&tie, m).ok().map(|v| v.raw() as i128),
                fits(want).then_some(want),
                "F={F} tie {tie} {m:?}"
            );
            let want = rnd(r as i128 * p2(F), p10(d), m);
            assert_eq!(
                Fx32::<F>::parse(&text, m).ok().map(|v| v.raw() as i128),
                fits(want).then_some(want),
                "F={F} D={d} {text} {m:?}"
            );
        }
    }
}

#[test]
fn grid_fx_parse() {
    each!(
        fx_parse_chk,
        [
            0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23,
            24, 25, 26, 27, 28, 29, 30
        ]
    );
}

/// The same for `Fx64<F>`, with the decimal written by `Dec64`.
fn fx64_parse_chk<const F: u32>() {
    let g = grid64(0x64A0 + F as u64);
    for (k, &r) in g.iter().enumerate() {
        let x = Fx64::<F>::from_raw(r);
        let exact = binary_text(r as i128, F);
        let tie = binary_text(2 * r as i128 + 1, F + 1);
        let d = (k % 19) as u32;
        let text = Dec64::<18>::from_raw(r).to_string();
        // Keep D digits of the 18: the same digits read as a shorter decimal.
        let text = &text[..text.len() - (18 - d as usize) - usize::from(d == 0)];
        let digits: String = text.chars().filter(|c| *c != '.').collect();
        let num: i128 = digits.parse().expect("an integer");
        for m in MODES {
            assert_eq!(Fx64::<F>::parse(&exact, m), Ok(x), "F={F} {exact} {m:?}");
            let want = rnd(2 * r as i128 + 1, 2, m);
            assert_eq!(
                Fx64::<F>::parse(&tie, m).ok().map(|v| v.raw() as i128),
                fits64(want).then_some(want),
                "F={F} tie {tie} {m:?}"
            );
            // |num| < 10^(1 + d) here and F <= 62: the product fits i128.
            let want = rnd(num << F, p10(d), m);
            let negative_zero = num == 0 && text.starts_with('-');
            if !negative_zero {
                assert_eq!(
                    Fx64::<F>::parse(text, m).ok().map(|v| v.raw() as i128),
                    fits64(want).then_some(want),
                    "F={F} D={d} {text} {m:?}"
                );
            }
        }
    }
}

#[test]
fn grid_fx64_parse() {
    each!(
        fx64_parse_chk,
        [
            0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23,
            24, 25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 41, 42, 43, 44, 45,
            46, 47, 48, 49, 50, 51, 52, 53, 54, 55, 56, 57, 58, 59, 60, 61, 62
        ]
    );
}

/// The decimal text of a binary value: the exact value rounded once to
/// DIGITS digits, written as an integer with a point DIGITS from the end.
fn fx_display_chk<const DIGITS: u32, const F: u32>() {
    let s = singles(DIGITS as u64 * 71 + F as u64 + 11);
    for m in MODES {
        for (i, &r) in s.iter().enumerate() {
            let shown = Fx32::<F>::from_raw(r).display::<DIGITS>(m);
            let exact = rnd(r as i128 * p10(DIGITS), p2(F), m);
            assert_eq!(
                shown.scaled() as i128,
                exact,
                "F={F} DIGITS={DIGITS} {r} {m:?}"
            );
            let mag = exact.abs();
            let sign = if exact < 0 { "-" } else { "" };
            let want = if DIGITS == 0 {
                format!("{sign}{mag}")
            } else {
                let frac = format!("{:09}", mag % p10(DIGITS));
                let frac = &frac[9 - DIGITS as usize..];
                format!("{sign}{}.{frac}", mag / p10(DIGITS))
            };
            assert_eq!(format!("{shown}"), want, "F={F} DIGITS={DIGITS} {r} {m:?}");
            // The flags do not depend on how the value was rounded, and one
            // value in eight keeps this test within the time of the emulated
            // targets.
            if m == NearestTiesEven && i % 8 == 0 {
                flags_chk(&shown, &want, exact < 0, DIGITS, r.unsigned_abs());
            }
            assert_eq!(format!("{shown:?}"), format!("FxDisplay<{DIGITS}>({want})"));
            if DIGITS >= F {
                // Exact: the text holds the value itself.
                assert_eq!(exact * p2(F), r as i128 * p10(DIGITS));
            }
        }
    }
}

#[test]
fn grid_fx_display() {
    cross2!(
        fx_display_chk,
        [0, 1, 2, 3, 4, 5, 6, 7, 8, 9],
        [
            0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23,
            24, 25, 26, 27, 28, 29, 30
        ]
    );
}

#[test]
fn grid_display_known() {
    assert_eq!(format!("{}", Dec32::<2>::from_raw(-5)), "-0.05");
    assert_eq!(
        format!("{}", Dec32::<9>::from_raw(i32::MIN)),
        "-2.147483648"
    );
    assert_eq!(format!("{}", Dec32::<0>::from_raw(i32::MIN)), "-2147483648");
    assert_eq!(format!("{}", Dec32::<9>::from_raw(-1)), "-0.000000001");
    assert_eq!(format!("{}", Dec32::<9>::from_raw(0)), "0.000000000");
}

/// The decimal text of a 64-bit binary value: the exact value rounded once
/// to DIGITS digits, written as an integer with a point DIGITS from the end.
fn fx64_display_chk<const DIGITS: u32, const F: u32>() {
    let g = grid64(0xD15 + (DIGITS * 64 + F) as u64);
    for m in MODES {
        for &r in &g {
            let shown = Fx64::<F>::from_raw(r).display::<DIGITS>(m);
            let exact = rnd(r as i128 * p10(DIGITS), p2(F), m);
            assert_eq!(shown.scaled(), exact, "F={F} DIGITS={DIGITS} {r} {m:?}");
            let mag = exact.unsigned_abs();
            let sign = if exact < 0 { "-" } else { "" };
            let ten = 10u128.pow(DIGITS);
            let want = if DIGITS == 0 {
                format!("{sign}{mag}")
            } else {
                let frac = format!("{:018}", mag % ten);
                let frac = &frac[18 - DIGITS as usize..];
                format!("{sign}{}.{frac}", mag / ten)
            };
            assert_eq!(format!("{shown}"), want, "F={F} DIGITS={DIGITS} {r} {m:?}");
            if DIGITS >= F {
                // Exact: the text holds the value itself.
                assert_eq!(exact * p2(F), r as i128 * p10(DIGITS));
            }
            // The text of the 32-bit type, where both exist.
            if let (true, Ok(n)) = (F <= 30 && DIGITS <= 9, i32::try_from(r)) {
                assert_eq!(
                    fx32_text::<DIGITS, F>(n, m),
                    want,
                    "F={F} DIGITS={DIGITS} {r}"
                );
            }
        }
    }
}

/// `Fx32::display` for a format the 32-bit type has; never called otherwise.
fn fx32_text<const DIGITS: u32, const F: u32>(r: i32, m: Rounding) -> String {
    match (F, DIGITS) {
        (0, 0) => Fx32::<0>::from_raw(r).display::<0>(m).to_string(),
        (0, 9) => Fx32::<0>::from_raw(r).display::<9>(m).to_string(),
        (1, 0) => Fx32::<1>::from_raw(r).display::<0>(m).to_string(),
        (16, 4) => Fx32::<16>::from_raw(r).display::<4>(m).to_string(),
        (30, 9) => Fx32::<30>::from_raw(r).display::<9>(m).to_string(),
        (30, 0) => Fx32::<30>::from_raw(r).display::<0>(m).to_string(),
        _ => {
            // Every other pair: the definition, which `grid_fx_display` holds
            // the 32-bit text to.
            let exact = rnd(r as i128 * p10(DIGITS), p2(F), m);
            let (mag, sign) = (exact.unsigned_abs(), if exact < 0 { "-" } else { "" });
            let ten = 10u128.pow(DIGITS);
            if DIGITS == 0 {
                format!("{sign}{mag}")
            } else {
                format!("{sign}{}.{:0w$}", mag / ten, mag % ten, w = DIGITS as usize)
            }
        }
    }
}

/// Every `DIGITS` with every `F`: 19 by 63 pairs.
#[test]
fn grid_fx64_display() {
    cross2!(
        fx64_display_chk,
        [
            0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18
        ],
        [
            0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23,
            24, 25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 41, 42, 43, 44, 45,
            46, 47, 48, 49, 50, 51, 52, 53, 54, 55, 56, 57, 58, 59, 60, 61, 62
        ]
    );
}

/// The decimal text of `raw * 10^-digits`, from the integer formatting of
/// the standard library: sign, integer part, a point and `digits` digits.
fn text_of(raw: i128, digits: u32) -> String {
    let (mag, sign) = (raw.unsigned_abs(), if raw < 0 { "-" } else { "" });
    if digits == 0 {
        return format!("{sign}{mag}");
    }
    let one = 10u128.pow(digits);
    let frac = format!("{:018}", mag % one);
    let frac = &frac[18 - digits as usize..];
    format!("{sign}{}.{frac}", mag / one)
}

/// The contract of a `checked_text` on its buffer: `want` at its start when
/// it is long enough, with nothing written after; `None`, and nothing
/// written, for every shorter one.
fn check_text(
    want: &str,
    max_len: usize,
    write: impl for<'a> Fn(&'a mut [u8]) -> Option<&'a [u8]>,
) {
    let len = want.len();
    assert!(len <= max_len, "{want}: longer than TEXT_LEN = {max_len}");
    for size in 0..=max_len + 1 {
        let mut buf = vec![b'#'; size];
        if size < len {
            assert_eq!(write(&mut buf), None, "{want} into {size}");
            assert!(buf.iter().all(|&b| b == b'#'), "{want} into {size}");
        } else {
            assert_eq!(write(&mut buf), Some(want.as_bytes()), "{want} into {size}");
            assert_eq!(&buf[..len], want.as_bytes(), "{want} into {size}");
            assert!(buf[len..].iter().all(|&b| b == b'#'), "{want} into {size}");
        }
    }
}

/// `checked_text` of a `Dec32<D>`: the reference text, the text of
/// `Display`, and the contract on the buffer; the longest text fills
/// `TEXT_LEN` exactly.
fn dec_text_chk<const D: u32>() {
    for &r in &singles(D as u64 + 0x7E87) {
        let x = Dec32::<D>::from_raw(r);
        let want = text_of(r as i128, D);
        assert_eq!(x.to_string(), want);
        check_text(&want, Dec32::<D>::TEXT_LEN, |buf| x.checked_text(buf));
    }
    let longest = text_of(i32::MIN as i128, D);
    assert_eq!(longest.len(), Dec32::<D>::TEXT_LEN, "D={D}");
}

/// The same for a `Dec64<D>`.
fn dec64_text_chk<const D: u32>() {
    for &r in &grid64(D as u64 + 0x7E88) {
        let x = Dec64::<D>::from_raw(r);
        let want = text_of(r as i128, D);
        assert_eq!(x.to_string(), want);
        check_text(&want, Dec64::<D>::TEXT_LEN, |buf| x.checked_text(buf));
    }
    let longest = text_of(i64::MIN as i128, D);
    assert_eq!(longest.len(), Dec64::<D>::TEXT_LEN, "D={D}");
}

/// The same for the text of an `Fx32<F>` rounded to `DIGITS` digits; the
/// longest text of all is that of the least `Fx32<0>`.
fn fx_text_chk<const DIGITS: u32, const F: u32>() {
    for m in [Rounding::Floor, Rounding::NearestTiesEven] {
        for &r in &singles(DIGITS as u64 * 73 + F as u64 + 0x7E89) {
            let shown = Fx32::<F>::from_raw(r).display::<DIGITS>(m);
            let want = text_of(shown.scaled() as i128, DIGITS);
            assert_eq!(shown.to_string(), want);
            check_text(&want, FxDisplay::<DIGITS>::TEXT_LEN, |buf| {
                shown.checked_text(buf)
            });
        }
    }
    if F == 0 {
        let longest = Fx32::<0>::MIN.display::<DIGITS>(Rounding::Floor);
        let mut buf = [0u8; 32];
        assert_eq!(
            longest.checked_text(&mut buf).map(<[u8]>::len),
            Some(FxDisplay::<DIGITS>::TEXT_LEN),
            "DIGITS={DIGITS}"
        );
    }
}

#[test]
fn grid_text_bytes() {
    each!(dec_text_chk, [0, 1, 2, 3, 4, 5, 6, 7, 8, 9]);
    each!(
        dec64_text_chk,
        [
            0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18
        ]
    );
    cross2!(
        fx_text_chk,
        [0, 1, 2, 3, 4, 5, 6, 7, 8, 9],
        [
            0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23,
            24, 25, 26, 27, 28, 29, 30
        ]
    );
}
