//! Decimal text: any bytes are parsed as an independent reader parses them,
//! and every value prints to text that parses back to itself.
#![no_main]

use libfuzzer_sys::fuzz_target;
use safenum::{Dec32, Dec64};
use safenum_fuzz::common::{parse_ref, parse_ref64};
use safenum_fuzz::{Reader, with_pair, with_wide_pair};

fn narrow<const D: u32, const F: u32>(text: &str, r: i32) {
    let got = Dec32::<D>::parse(text).map(|x| i128::from(x.raw()));
    assert_eq!(got, parse_ref(text, D), "{text:?}");
    assert_eq!(text.parse::<Dec32<D>>().map(|x| i128::from(x.raw())), got);
    let x = Dec32::<D>::from_raw(r);
    assert_eq!(Dec32::<D>::parse(&x.to_string()), Ok(x));
}

fn wide<const D: u32, const F: u32>(text: &str, r: i64) {
    let got = Dec64::<D>::parse(text).map(|x| i128::from(x.raw()));
    assert_eq!(got, parse_ref64(text, D), "{text:?}");
    let x = Dec64::<D>::from_raw(r);
    assert_eq!(Dec64::<D>::parse(&x.to_string()), Ok(x));
}

fuzz_target!(|data: &[u8]| {
    let mut input = Reader::new(data);
    let (Some(sel), Some(r)) = (input.u8(), input.i64()) else {
        return;
    };
    // The parsers take a `&str`: bytes that are not UTF-8 never reach them.
    let Ok(text) = core::str::from_utf8(input.rest()) else {
        return;
    };
    with_pair!(sel, narrow(text, r as i32));
    with_wide_pair!(sel, wide(text, r));
});
