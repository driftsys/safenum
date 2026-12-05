//! Kani proof harnesses. Compiled only under `cargo kani` (`#[cfg(kani)]`).
//!
//! One harness per parameter combination actually used (technote 6.1), not
//! per possible combination: the working pair is `Dec<2>` <-> `Fx<24>`.
//! Each harness is referenced from the matching page in `docs/`.

use crate::{Dec, Fx, Rounding, div_round, sat_i32};

fn any_mode() -> Rounding {
    match kani::any::<u8>() % 4 {
        0 => Rounding::Floor,
        1 => Rounding::Trunc,
        2 => Rounding::NearestTiesAway,
        _ => Rounding::NearestTiesEven,
    }
}

fn any_nearest() -> Rounding {
    if kani::any() {
        Rounding::NearestTiesAway
    } else {
        Rounding::NearestTiesEven
    }
}

/// `2^24`, the raw value of 1.0 in `Fx<24>`.
const ONE_24: i64 = 1 << 24;

/// div_round never panics, and is `None` only in the documented cases.
#[kani::proof]
fn div_round_total() {
    let (n, d): (i64, i64) = (kani::any(), kani::any());
    let r = div_round(n, d, any_mode());
    let undefined = d == 0 || (d < 0 && (n == i64::MIN || d == i64::MIN));
    assert!(r.is_none() == undefined);
}

/// sat_i32 clamps and is the identity inside the range.
#[kani::proof]
fn sat_i32_correct() {
    let x: i64 = kani::any();
    let s = sat_i32(x) as i64;
    if x > i32::MAX as i64 {
        assert!(s == i32::MAX as i64);
    } else if x < i32::MIN as i64 {
        assert!(s == i32::MIN as i64);
    } else {
        assert!(s == x);
    }
}

/// Dec<2> -> Fx<24>: no panic for any input and any mode; outside the
/// Q8.24 range the result saturates; inside it, the nearest modes err by
/// at most half an LSB: `|fx * 100 - raw * 2^24| * 2 <= 100`.
#[kani::proof]
fn dec2_to_fx24_bound() {
    let raw: i32 = kani::any();
    let mode = any_mode();
    let fx: Fx<24> = Dec::<2>::from_raw(raw).to_fx(mode);
    if raw >= 12_800 {
        assert!(fx.raw() == i32::MAX);
    } else if raw < -12_800 {
        assert!(fx.raw() == i32::MIN);
    } else {
        let err = (fx.raw() as i64) * 100 - (raw as i64) * ONE_24;
        match mode {
            Rounding::Floor => assert!(-100 < err && err <= 0),
            Rounding::Trunc => assert!(-100 < err && err < 100),
            _ => assert!(-50 <= err && err <= 50),
        }
    }
}

/// Dec<2> -> Fx<24> is monotonic (including across saturation).
#[kani::proof]
fn dec2_to_fx24_monotonic() {
    let (a, b): (i32, i32) = (kani::any(), kani::any());
    kani::assume(a <= b);
    let mode = any_mode();
    let x: Fx<24> = Dec::<2>::from_raw(a).to_fx(mode);
    let y: Fx<24> = Dec::<2>::from_raw(b).to_fx(mode);
    assert!(x <= y);
}

/// Fx<24> -> Dec<2>: never saturates, and the nearest modes err by at most
/// half a decimal step: `|dec * 2^24 - raw * 100| * 2 <= 2^24`.
#[kani::proof]
fn fx24_to_dec2_bound() {
    let raw: i32 = kani::any();
    let mode = any_nearest();
    let dec: Dec<2> = Fx::<24>::from_raw(raw).to_dec(mode);
    let err = (dec.raw() as i64) * ONE_24 - (raw as i64) * 100;
    assert!(-ONE_24 / 2 <= err && err <= ONE_24 / 2);
}

/// Round trip Dec<2> -> Fx<24> -> Dec<2> is the identity wherever the
/// first step does not saturate. This is what justifies F = 24.
#[kani::proof]
fn dec2_fx24_roundtrip() {
    let raw: i32 = kani::any();
    kani::assume(-12_800 <= raw && raw < 12_800);
    let fx: Fx<24> = Dec::<2>::from_raw(raw).to_fx(any_nearest());
    let back: Dec<2> = fx.to_dec(any_nearest());
    assert!(back.raw() == raw);
}

/// Fx<24> multiply: no panic, and saturates in the right direction.
#[kani::proof]
fn fx24_mul_total() {
    let (a, b): (i32, i32) = (kani::any(), kani::any());
    let p = Fx::<24>::from_raw(a).saturating_mul(Fx::from_raw(b), any_mode());
    if a == 0 || b == 0 {
        assert!(p.raw() == 0);
    } else if (a < 0) == (b < 0) {
        assert!(p.raw() >= 0);
    } else {
        assert!(p.raw() <= 0);
    }
}

/// Fx<24> divide: no panic; `None` on a zero divisor.
#[kani::proof]
fn fx24_div_total() {
    let (a, b): (i32, i32) = (kani::any(), kani::any());
    let q = Fx::<24>::from_raw(a).checked_div(Fx::from_raw(b), any_mode());
    if b == 0 {
        assert!(q.is_none());
    }
}

/// Dec<2> display rounding: no panic and `|result| <= |raw|`.
#[kani::proof]
fn dec2_round_to_int_bounded() {
    let raw: i32 = kani::any();
    let r = Dec::<2>::from_raw(raw).round_to_int(any_mode()) as i64;
    let a = (raw as i64).abs();
    assert!(-a <= r && r <= a);
}

/// Checked/saturating add and sub never panic and agree with each other.
#[kani::proof]
fn dec_add_sub_total() {
    let (a, b): (Dec<2>, Dec<2>) = (Dec::from_raw(kani::any()), Dec::from_raw(kani::any()));
    if let Some(s) = a.checked_add(b) {
        assert!(s == a.saturating_add(b));
    }
    if let Some(d) = a.checked_sub(b) {
        assert!(d == a.saturating_sub(b));
    }
    let _ = a.checked_neg();
    let _ = a.checked_abs();
}
