//! Products, quotients and conversions of the 64-bit types, against the exact
//! quotient rounded per mode.
#![no_main]

use libfuzzer_sys::fuzz_target;
use safenum::{Dec64, Fx64, Rounding};
use safenum_fuzz::common::{exact_round_wide, fit64, sat64};
use safenum_fuzz::{Reader, with_wide_pair};

/// The rounded quotient over a divisor of either sign, `None` for zero.
fn quotient(n: i128, d: i128, m: Rounding) -> Option<i128> {
    match d {
        0 => None,
        d if d < 0 => Some(exact_round_wide(-n, -d, m)),
        d => Some(exact_round_wide(n, d, m)),
    }
}

fn pair<const D: u32, const F: u32>(a: i64, b: i64, m: Rounding) {
    let (ten, two) = (10i128.pow(D), 1i128 << F);
    let (n, k) = (i128::from(a), i128::from(b));

    let raw = |x: Fx64<F>| i128::from(x.raw());
    let (x, y) = (Fx64::<F>::from_raw(a), Fx64::<F>::from_raw(b));
    let want = exact_round_wide(n * k, two, m);
    assert_eq!(x.checked_mul(y, m).map(raw), fit64(want));
    assert_eq!(raw(x.saturating_mul(y, m)), sat64(want));
    let want = quotient(n * two, k, m);
    assert_eq!(x.checked_div(y, m).map(raw), want.and_then(fit64));
    assert_eq!(x.saturating_div(y, m).map(raw), want.map(sat64));
    assert_eq!(x.checked_add(y).map(raw), fit64(n + k));
    assert_eq!(x.checked_sub(y).map(raw), fit64(n - k));
    let want = exact_round_wide(n * ten, two, m);
    assert_eq!(
        x.checked_to_dec::<D>(m).map(|v| i128::from(v.raw())),
        fit64(want)
    );
    assert_eq!(i128::from(x.saturating_to_dec::<D>(m).raw()), sat64(want));

    let raw = |x: Dec64<D>| i128::from(x.raw());
    let (p, q) = (Dec64::<D>::from_raw(a), Dec64::<D>::from_raw(b));
    let want = exact_round_wide(n * k, ten, m);
    assert_eq!(p.checked_mul(q, m).map(raw), fit64(want));
    assert_eq!(raw(p.saturating_mul(q, m)), sat64(want));
    let want = quotient(n * ten, k, m);
    assert_eq!(p.checked_div(q, m).map(raw), want.and_then(fit64));
    assert_eq!(p.checked_add(q).map(raw), fit64(n + k));
    assert_eq!(p.checked_sub(q).map(raw), fit64(n - k));
    let want = exact_round_wide(n * two, ten, m);
    assert_eq!(
        p.checked_to_fx::<F>(m).map(|v| i128::from(v.raw())),
        fit64(want)
    );
    assert_eq!(i128::from(p.saturating_to_fx::<F>(m).raw()), sat64(want));
}

fuzz_target!(|data: &[u8]| {
    let mut input = Reader::new(data);
    let (Some(sel), Some(m), Some(a), Some(b)) =
        (input.u8(), input.mode(), input.i64(), input.i64())
    else {
        return;
    };
    with_wide_pair!(sel, pair(a, b, m));
});
