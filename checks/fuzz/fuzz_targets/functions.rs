//! The faithful functions (exponentials, logarithms, power, sine, cosine,
//! arctangent) of the 32-bit types, against a 256-bit reference and the
//! error bound of each kernel.
#![no_main]

use libfuzzer_sys::fuzz_target;
use safenum::{Dec32, Fx32, Rounding};
use safenum_fuzz::common::big::{Base, exp_ref, log_ref};
use safenum_fuzz::common::faithful::{
    check_atan2, check_faithful, check_faithful_signed, check_pow, check_trig, log_eta,
};
use safenum_fuzz::{Reader, with_pair};

const BASES: [Base; 3] = [Base::E, Base::Two, Base::Ten];

fn ok(result: Result<(), String>) {
    if let Err(why) = result {
        panic!("{why}");
    }
}

fn log(got: Option<i32>, base: Base, r: i32, den: u64, m: Rounding) {
    if r <= 0 {
        assert_eq!(got, None);
        return;
    }
    let (neg, y) = log_ref(base, r as u64, den, den);
    ok(check_faithful_signed(got, neg, &y, m, &log_eta(den)));
}

fn pair<const D: u32, const F: u32>(op: u8, a: i32, b: i32, m: Rounding) {
    let (dec, fx) = (10u64.pow(D), 1u64 << F);
    let (x, p) = (Fx32::<F>::from_raw(a), Dec32::<D>::from_raw(a));
    let base = BASES[usize::from(op / 8) % 3];
    match op % 8 {
        0 => {
            let got = match base {
                Base::E => x.checked_exp(m),
                Base::Two => x.checked_exp2(m),
                Base::Ten => x.checked_exp10(m),
            };
            ok(check_faithful(
                got.map(|v| v.raw()),
                &exp_ref(base, i64::from(a), fx, fx),
                m,
            ));
        }
        1 => {
            let got = match base {
                Base::E => p.checked_exp(m),
                Base::Two => p.checked_exp2(m),
                Base::Ten => p.checked_exp10(m),
            };
            ok(check_faithful(
                got.map(|v| v.raw()),
                &exp_ref(base, i64::from(a), dec, dec),
                m,
            ));
        }
        2 => {
            let got = match base {
                Base::E => x.checked_ln(m),
                Base::Two => x.checked_log2(m),
                Base::Ten => x.checked_log10(m),
            };
            log(got.map(|v| v.raw()), base, a, fx, m);
        }
        3 => {
            let got = match base {
                Base::E => p.checked_ln(m),
                Base::Two => p.checked_log2(m),
                Base::Ten => p.checked_log10(m),
            };
            log(got.map(|v| v.raw()), base, a, dec, m);
        }
        4 => {
            ok(check_trig(x.sin(m).raw(), a, fx, false, m));
            ok(check_trig(x.cos(m).raw(), a, fx, true, m));
            ok(check_trig(p.sin(m).raw(), a, dec, false, m));
            ok(check_trig(p.cos(m).raw(), a, dec, true, m));
        }
        5 => {
            let got = x.checked_atan2(Fx32::from_raw(b), m);
            ok(check_atan2(got.map(|v| v.raw()), a, b, fx, m));
            let got = p.checked_atan2(Dec32::from_raw(b), m);
            ok(check_atan2(got.map(|v| v.raw()), a, b, dec, m));
        }
        6 => {
            let got = x.checked_pow(Fx32::from_raw(b), m);
            ok(check_pow(got.map(|v| v.raw()), a, b, fx, m));
        }
        _ => {
            let got = p.checked_pow(Dec32::from_raw(b), m);
            ok(check_pow(got.map(|v| v.raw()), a, b, dec, m));
        }
    }
}

fuzz_target!(|data: &[u8]| {
    let mut input = Reader::new(data);
    let (Some(sel), Some(op), Some(m), Some(a), Some(b)) = (
        input.u8(),
        input.u8(),
        input.mode(),
        input.i32(),
        input.i32(),
    ) else {
        return;
    };
    with_pair!(sel, pair(op, a, b, m));
});
