//! Products, quotients, reciprocal, square root and hypotenuse of the 32-bit
//! types, against the exact value rounded per mode.
#![no_main]

use libfuzzer_sys::fuzz_target;
use safenum::{Dec32, Fx32, Rounding};
use safenum_fuzz::common::{exact_round, fit, is_rounded_sqrt, sat};
use safenum_fuzz::{Reader, with_pair};

/// The rounded quotient over a divisor of either sign, `None` for zero.
fn quotient(n: i128, d: i128, m: Rounding) -> Option<i128> {
    match d {
        0 => None,
        d if d < 0 => Some(exact_round(-n, -d, m)),
        d => Some(exact_round(n, d, m)),
    }
}

fn pair<const D: u32, const F: u32>(a: i32, b: i32, m: Rounding) {
    let (ten, two) = (10i128.pow(D), 1i128 << F);
    let (n, k) = (i128::from(a), i128::from(b));
    let raw = |x: Fx32<F>| i128::from(x.raw());
    let (x, y) = (Fx32::<F>::from_raw(a), Fx32::<F>::from_raw(b));

    let want = exact_round(n * k, two, m);
    assert_eq!(x.checked_mul(y, m).map(raw), fit(want));
    assert_eq!(raw(x.saturating_mul(y, m)), sat(want));
    assert_eq!(
        x.checked_div(y, m).map(raw),
        quotient(n * two, k, m).and_then(fit)
    );
    assert_eq!(x.checked_mul_int(b).map(raw), fit(n * k));
    assert_eq!(
        x.checked_div_int(b, m).map(raw),
        quotient(n, k, m).and_then(fit)
    );
    assert_eq!(
        x.checked_recip(m).map(raw),
        quotient(two * two, n, m).and_then(fit)
    );
    assert_eq!(x.checked_add(y).map(raw), fit(n + k));
    assert_eq!(x.checked_sub(y).map(raw), fit(n - k));
    match x.checked_sqrt(m) {
        None => assert!(a < 0),
        Some(r) => assert!(
            a >= 0 && r.raw() >= 0 && is_rounded_sqrt((n * two) as u128, m, r.raw() as u128)
        ),
    }

    let raw = |x: Dec32<D>| i128::from(x.raw());
    let (p, q) = (Dec32::<D>::from_raw(a), Dec32::<D>::from_raw(b));
    assert_eq!(
        p.checked_div(q, m).map(raw),
        quotient(n * ten, k, m).and_then(fit)
    );
    assert_eq!(p.checked_mul_int(b).map(raw), fit(n * k));
    let product = exact_round(n * k, ten, m);
    assert_eq!(p.checked_mul(q, m).map(raw), fit(product));
    assert_eq!(raw(p.saturating_mul(q, m)), sat(product));
    assert_eq!(
        p.checked_div_int(b, m).map(raw),
        quotient(n, k, m).and_then(fit)
    );
    assert_eq!(
        p.checked_recip(m).map(raw),
        quotient(ten * ten, n, m).and_then(fit)
    );
    assert_eq!(p.checked_add(q).map(raw), fit(n + k));
    assert_eq!(p.checked_sub(q).map(raw), fit(n - k));
    match p.checked_sqrt(m) {
        None => assert!(a < 0),
        Some(r) => assert!(
            a >= 0 && r.raw() >= 0 && is_rounded_sqrt((n * ten) as u128, m, r.raw() as u128)
        ),
    }

    // The hypotenuse does not depend on the scale: both types agree.
    let sum = (n * n + k * k) as u128;
    let hyp = x.checked_hypot(y, m).map(|v| v.raw());
    assert_eq!(hyp, p.checked_hypot(q, m).map(|v| v.raw()));
    match hyp {
        Some(r) => assert!(r >= 0 && is_rounded_sqrt(sum, m, r as u128)),
        None => {
            assert!(sum > (i32::MAX as u128).pow(2) && !is_rounded_sqrt(sum, m, i32::MAX as u128))
        }
    }
}

fuzz_target!(|data: &[u8]| {
    let mut input = Reader::new(data);
    let (Some(sel), Some(m), Some(a), Some(b)) =
        (input.u8(), input.mode(), input.i32(), input.i32())
    else {
        return;
    };
    with_pair!(sel, pair(a, b, m));
});
