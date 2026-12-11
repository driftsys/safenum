//! Conversions: decimal to binary and back, rescaling within a base, and
//! rounding to an integer, against the exact quotient rounded per mode.
#![no_main]

use libfuzzer_sys::fuzz_target;
use safenum::{Dec32, Fx32, Rounding};
use safenum_fuzz::common::{exact_round, fit, sat};
use safenum_fuzz::{Reader, with_pair};

fn pair<const D: u32, const F: u32>(r: i32, m: Rounding) {
    let (ten, two) = (10i128.pow(D), 1i128 << F);
    let n = i128::from(r);

    let dec = Dec32::<D>::from_raw(r);
    let want = exact_round(n * two, ten, m);
    assert_eq!(
        dec.checked_to_fx::<F>(m).map(|x| i128::from(x.raw())),
        fit(want)
    );
    assert_eq!(i128::from(dec.saturating_to_fx::<F>(m).raw()), sat(want));
    assert_eq!(i128::from(dec.round_to_int(m)), exact_round(n, ten, m));

    let fx = Fx32::<F>::from_raw(r);
    let want = exact_round(n * ten, two, m);
    assert_eq!(
        fx.checked_to_dec::<D>(m).map(|x| i128::from(x.raw())),
        fit(want)
    );
    assert_eq!(i128::from(fx.saturating_to_dec::<D>(m).raw()), sat(want));
    assert_eq!(i128::from(fx.round_to_int(m)), exact_round(n, two, m));
}

/// Rescaling from the scales `(D, F)` to `(E, G)`.
fn rescale<const D: u32, const F: u32, const E: u32, const G: u32>(r: i32, m: Rounding) {
    let n = i128::from(r);
    let want = if E >= D {
        n * 10i128.pow(E - D)
    } else {
        exact_round(n, 10i128.pow(D - E), m)
    };
    let got: Option<Dec32<E>> = Dec32::<D>::from_raw(r).checked_rescale(m);
    assert_eq!(got.map(|x| i128::from(x.raw())), fit(want));

    let want = if G >= F {
        n << (G - F)
    } else {
        exact_round(n, 1i128 << (F - G), m)
    };
    let got: Option<Fx32<G>> = Fx32::<F>::from_raw(r).checked_rescale(m);
    assert_eq!(got.map(|x| i128::from(x.raw())), fit(want));
}

/// Rescales from the pair that `from` picks to the pair `(E, G)`. A const
/// parameter cannot come from a value, so the source pair is matched here.
fn rescale_to<const E: u32, const G: u32>(from: u8, r: i32, m: Rounding) {
    macro_rules! source {
        ($($i:literal => ($d:literal, $f:literal)),*) => {
            match from % 10 {
                $($i => rescale::<$d, $f, E, G>(r, m),)*
                _ => rescale::<0, 30, E, G>(r, m),
            }
        };
    }
    source!(0 => (2, 24), 1 => (0, 0), 2 => (9, 30), 3 => (1, 1), 4 => (4, 16),
            5 => (2, 16), 6 => (3, 8), 7 => (6, 20), 8 => (9, 0));
}

fuzz_target!(|data: &[u8]| {
    let mut input = Reader::new(data);
    let (Some(sel), Some(to), Some(m), Some(r)) =
        (input.u8(), input.u8(), input.mode(), input.i32())
    else {
        return;
    };
    with_pair!(sel, pair(r, m));
    with_pair!(to, rescale_to(sel, r, m));
});
