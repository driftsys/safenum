//! Kani proof harnesses. Compiled only under `cargo kani` (`#[cfg(kani)]`).
//!
//! One harness per parameter combination actually used, not per possible
//! combination: the working pair is `Dec32<2>` <-> `Fx32<24>`. The other
//! combinations are covered by the tests (`tests/grid_*.rs` sweep them all).
//! Each harness is referenced from the matching page in `docs/`.

use core::sync::atomic::{AtomicI64, AtomicU8, AtomicU64, Ordering};

use crate::atan::{angle, quotient7};
use crate::atan64;
use crate::buffer::{decimal_len_32, decimal_len_64, write_decimal_32, write_decimal_64};
use crate::convert::{
    Divisor, Reciprocal, div_nz, div_round_by_mul, div_round_pos, div_round_wide_by_mul,
    div_round_wide_run_mul, interp_round, isqrt_rem, sat_i32, shr_round,
};
use crate::debug::TypeName;
use crate::exp::exp2_magnitude;
use crate::exp64;
use crate::int128::{
    Sum, div_round_wide, fit_i64, interp_round_run, isqrt_normalized, isqrt_rem_half,
    isqrt_rem_wide, isqrt_rem_word, round_magnitude_wide, sat_i64, shr_round_wide,
};
use crate::log::{log_round, log2_int, log2_short};
use crate::log64;
use crate::model::{self, allows};
use crate::parse::{scale_fraction, scale_fraction_wide};
use crate::pow::{
    dec_scale, exponent, fx_scale, is_even_power_residue, log2_wide, lowest as pow_lowest_terms,
    pow_u64, reduced as pow_reduced_terms, root, scale_root,
};
use crate::pow64;
use crate::text::field;
use crate::trig::{
    COS_POLY, SHORT_SCALE, SIN_POLY, dec_sin_cos, dec_sin_cos_turns, fx_sin_cos, fx_sin_cos_turns,
    high3, magnitude, magnitude_short, poly, poly_short, reduce,
};
use crate::trig64;
use crate::wide::U128;
use crate::{
    Dec32, Dec64, Fx32, Fx64, Integrator, Linear, LowPass, MovingAverage, Rounding, Signal,
    SignalDef, div_round,
};

fn any_mode() -> Rounding {
    match kani::any::<u8>() % 6 {
        0 => Rounding::Floor,
        1 => Rounding::Ceil,
        2 => Rounding::Trunc,
        3 => Rounding::NearestTiesAway,
        4 => Rounding::NearestTiesEven,
        _ => Rounding::NearestTiesUp,
    }
}

/// `2^24`, the raw value of 1.0 in `Fx32<24>`.
const ONE_24: i64 = 1 << 24;

/// div_round never panics, for every pair of i64 operands and every mode,
/// and is `None` only when no i64 answer exists.
#[kani::proof]
fn div_round_total() {
    let (n, d): (i64, i64) = (kani::any(), kani::any());
    let r = div_round(n, d, any_mode());
    let undefined = d == 0 || (n == i64::MIN && d == -1);
    assert!(r.is_none() == undefined);
}

/// div_nz never panics, and is zero for a zero divisor, for every pair of
/// u64 operands. Its value for a non-zero divisor is checked on 16-bit by
/// 8-bit operands: a free 64-bit quotient is beyond the solver.
#[kani::proof]
fn div_nz_total() {
    let (n, d): (u64, u64) = (kani::any(), kani::any());
    let q = div_nz(n, d);
    if d == 0 {
        assert!(q == 0);
    } else {
        assert!(q <= n);
    }
}

/// The quotient and remainder by multiplication are those of the division:
/// `q * d + r = n` with `r < d` has one solution. The solver's cost grows
/// with the range of the quotient, which sets the domains below.
fn divisor_div_rem_is_exact(d: u64, n: u64) {
    let (q, r) = Divisor::new(d).div_rem(n);
    assert!(r < d);
    assert!(q as u128 * d as u128 + r as u128 == n as u128);
}

/// By one, where the multiplier is 2^64 and the shift is empty: every u64.
#[kani::proof]
fn divisor_div_rem_one() {
    divisor_div_rem_is_exact(1, kani::any());
}

/// By 10^18, the largest step and the scale of Dec64<18>: every u64.
#[kani::proof]
fn divisor_div_rem_e18() {
    divisor_div_rem_is_exact(1_000_000_000_000_000_000, kani::any());
}

/// By 10^9, the scale of Dec32<9>: dividends below 2^40.
#[kani::proof]
fn divisor_div_rem_e9_small() {
    let n: u64 = kani::any();
    kani::assume(n < 1 << 40);
    divisor_div_rem_is_exact(1_000_000_000, n);
}

/// The compiled div_round_by is div_round_pos, by 10^18: every i64, every mode.
#[kani::proof]
fn div_round_by_e18() {
    let (n, mode): (i64, Rounding) = (kani::any(), any_mode());
    let d = 1_000_000_000_000_000_000i64;
    let want = div_round_pos(n, d, mode);
    assert!(div_round_by_mul(n, Divisor::new(d as u64), mode) == want);
}

/// The same for a 128-bit dividend.
fn divisor_div_rem_wide_is_exact(d: u64, n: u128) {
    let (q, r) = Divisor::new(d).div_rem_wide(n);
    assert!(r < d);
    assert!(q.checked_mul(d as u128) == n.checked_sub(r as u128));
}

/// By 10^18, the scale of Dec64<18>: dividends below 2^70, which use both
/// digits of the long division.
#[kani::proof]
fn divisor_div_rem_wide_e18() {
    let n: u128 = kani::any();
    kani::assume(n < 1 << 70);
    divisor_div_rem_wide_is_exact(1_000_000_000_000_000_000, n);
}

/// By 10^4, the scale of Dec64<4>: dividends below 2^24.
#[kani::proof]
fn divisor_div_rem_wide_e4_small() {
    let n: u128 = kani::any();
    kani::assume(n < 1 << 24);
    divisor_div_rem_wide_is_exact(10_000, n);
}

/// The compiled div_round_wide_by is div_round_wide, by 10^18, for magnitudes below
/// 2^70: every mode.
#[kani::proof]
fn div_round_wide_by_e18() {
    let (n, mode): (i128, Rounding) = (kani::any(), any_mode());
    kani::assume(n > -(1 << 70) && n < 1 << 70);
    let d = 1_000_000_000_000_000_000u64;
    let want = div_round_wide(n, d as i128, mode);
    assert!(div_round_wide_by_mul(n, Divisor::new(d), mode) == want);
}

/// The reciprocal computed at run time is the one the division defines,
/// for every 8-bit divisor; none for zero.
#[kani::proof]
fn reciprocal_of_small() {
    let d: u8 = kani::any();
    let got = Reciprocal::of(d as u64);
    if d == 0 {
        assert!(got.is_none());
    } else {
        assert!(got == Some(Reciprocal::exact(d as u64)));
    }
}

/// The compiled div_round_wide_run is div_round_wide, for 8-bit dividends
/// and divisors up to 15: every mode. Zero for a zero divisor.
#[kani::proof]
fn div_round_wide_run_small() {
    let (n, d, mode): (i8, u8, Rounding) = (kani::any(), kani::any(), any_mode());
    kani::assume(d < 16);
    let got = div_round_wide_run_mul(n as i128, d as u64, mode);
    if d == 0 {
        assert!(got == 0);
    } else {
        assert!(got == div_round_wide(n as i128, d as i128, mode));
    }
}

/// div_nz is the quotient, on 16-bit dividends and 8-bit divisors.
#[kani::proof]
fn div_nz_value_small() {
    let (n, d): (u16, u8) = (kani::any(), kani::any());
    kani::assume(d != 0);
    assert!(div_nz(n as u64, d as u64) == (n / d as u16) as u64);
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

/// Dec32<2> -> Fx32<24>: no panic for any input and any mode; outside the
/// Q8.24 range the result saturates; inside it, the nearest modes err by
/// at most half an LSB: `|fx * 100 - raw * 2^24| * 2 <= 100`.
#[kani::proof]
fn dec2_to_fx24_bound() {
    let raw: i32 = kani::any();
    let mode = any_mode();
    let fx: Fx32<24> = Dec32::<2>::from_raw(raw).saturating_to_fx(mode);
    if raw >= 12_800 {
        assert!(fx.raw() == i32::MAX);
    } else if raw < -12_800 {
        assert!(fx.raw() == i32::MIN);
    } else {
        let err = (fx.raw() as i64) * 100 - (raw as i64) * ONE_24;
        match mode {
            Rounding::Floor => assert!(-100 < err && err <= 0),
            Rounding::Ceil => assert!(0 <= err && err < 100),
            // Towards zero: the binary value is never the larger magnitude.
            Rounding::Trunc if raw >= 0 => assert!(-100 < err && err <= 0),
            Rounding::Trunc => assert!(0 <= err && err < 100),
            _ => assert!(-50 <= err && err <= 50),
        }
    }
}

/// Dec32<2> -> Fx32<24> is monotonic (including across saturation).
#[kani::proof]
fn dec2_to_fx24_monotonic() {
    let (a, b): (i32, i32) = (kani::any(), kani::any());
    kani::assume(a <= b);
    let mode = any_mode();
    let x: Fx32<24> = Dec32::<2>::from_raw(a).saturating_to_fx(mode);
    let y: Fx32<24> = Dec32::<2>::from_raw(b).saturating_to_fx(mode);
    assert!(x <= y);
}

/// Fx32<24> -> Dec32<2>: never saturates. Error in units of `2^-24 * 0.01`:
/// below one decimal step for the directed modes, at most half a step for
/// the nearest modes.
#[kani::proof]
fn fx24_to_dec2_bound() {
    let raw: i32 = kani::any();
    let mode = any_mode();
    let dec: Dec32<2> = Fx32::<24>::from_raw(raw).saturating_to_dec(mode);
    let err = (dec.raw() as i64) * ONE_24 - (raw as i64) * 100;
    match mode {
        Rounding::Floor => assert!(-ONE_24 < err && err <= 0),
        Rounding::Ceil => assert!(0 <= err && err < ONE_24),
        // Towards zero: never the larger magnitude.
        Rounding::Trunc if raw >= 0 => assert!(-ONE_24 < err && err <= 0),
        Rounding::Trunc => assert!(0 <= err && err < ONE_24),
        _ => assert!(-ONE_24 / 2 <= err && err <= ONE_24 / 2),
    }
}

/// Round trip Dec32<2> -> Fx32<24> -> Dec32<2>, wherever the first step
/// does not saturate, for all thirty-six pairs of modes: the identity when the
/// way back rounds to nearest, at most one step off otherwise. This is what
/// justifies F = 24.
#[kani::proof]
fn dec2_fx24_roundtrip() {
    let raw: i32 = kani::any();
    kani::assume(-12_800 <= raw && raw < 12_800);
    let fx: Fx32<24> = Dec32::<2>::from_raw(raw).saturating_to_fx(any_mode());
    let back_mode = any_mode();
    let back: Dec32<2> = fx.saturating_to_dec(back_mode);
    match back_mode {
        Rounding::NearestTiesAway | Rounding::NearestTiesEven | Rounding::NearestTiesUp => {
            assert!(back.raw() == raw)
        }
        _ => assert!(raw - 1 <= back.raw() && back.raw() <= raw + 1),
    }
}

/// Fx32<24> -> Dec32<2> is monotonic.
#[kani::proof]
fn fx24_to_dec2_monotonic() {
    let (a, b): (i32, i32) = (kani::any(), kani::any());
    kani::assume(a <= b);
    let mode = any_mode();
    let x: Dec32<2> = Fx32::<24>::from_raw(a).saturating_to_dec(mode);
    let y: Dec32<2> = Fx32::<24>::from_raw(b).saturating_to_dec(mode);
    assert!(x <= y);
}

/// Fx32<0> -> Dec32<9> is the pair that saturates: exact for -2..=2, and
/// clamped toward the sign of the input outside.
#[kani::proof]
fn fx0_to_dec9_saturates() {
    let raw: i32 = kani::any();
    let dec: Dec32<9> = Fx32::<0>::from_raw(raw).saturating_to_dec(any_mode());
    if raw > 2 {
        assert!(dec == Dec32::MAX);
    } else if raw < -2 {
        assert!(dec == Dec32::MIN);
    } else {
        assert!(dec.raw() == raw * 1_000_000_000);
    }
}

/// Fx32<24> multiply: no panic; the result lies between the floor of the
/// exact product and the next value up, both clamped. This bounds the error
/// below one step in every mode and fixes the saturation on both sides.
#[kani::proof]
fn fx24_mul_total() {
    let (a, b): (i32, i32) = (kani::any(), kani::any());
    let p = Fx32::<24>::from_raw(a).saturating_mul(Fx32::from_raw(b), any_mode());
    let floor = ((a as i64) * (b as i64)) >> 24;
    assert!(sat_i32(floor) <= p.raw() && p.raw() <= sat_i32(floor + 1));
}

/// The accumulator of the sums, for every four 128-bit terms: its total is
/// the true sum when that fits an i128, `None` otherwise. The true sum is
/// rebuilt from the halves of the terms, which cannot overflow.
#[kani::proof]
fn sum_accumulator_exact() {
    const MASK: i128 = (1 << 64) - 1;
    let terms: [i128; 4] = kani::any();
    let (mut sum, mut high, mut low) = (Sum::ZERO, 0i128, 0i128);
    let mut i = 0;
    while i < 4 {
        sum = sum.add(terms[i]);
        high += terms[i] >> 64;
        low += terms[i] & MASK;
        i += 1;
    }
    high += low >> 64;
    low &= MASK;
    // high * 2^64 + low fits an i128 exactly when high fits an i64.
    let want = if i64::MIN as i128 <= high && high <= i64::MAX as i128 {
        Some((high << 64) | low)
    } else {
        None
    };
    assert!(sum.total() == want);
}

/// The dot product of two pairs on the 32-bit types, every four `i32` and
/// every mode: no panic, and a result is the exact sum of the two products
/// over `ONE`, rounded as the mode defines; `None` exactly when that leaves
/// the type. A slice of another length is refused.
macro_rules! dot_value_proof {
    ($name:ident, $ty:ty) => {
        #[kani::proof]
        #[kani::solver(kissat)]
        fn $name() {
            let (a, b, c, d): (i32, i32, i32, i32) =
                (kani::any(), kani::any(), kani::any(), kani::any());
            let mode = any_mode();
            let xs = [<$ty>::from_raw(a), <$ty>::from_raw(c)];
            let ys = [<$ty>::from_raw(b), <$ty>::from_raw(d)];
            let one = <$ty>::ONE.raw() as i128;
            let total = (a as i128) * (b as i128) + (c as i128) * (d as i128);
            match <$ty>::checked_dot(&xs, &ys, mode) {
                Some(v) => assert!(is_rounded_wide(total, one, mode, v.raw() as i128)),
                None => {
                    // Beyond the type: the floor of the quotient is at or past an end.
                    let max = (i32::MAX as i128) * one;
                    let min = (i32::MIN as i128) * one;
                    assert!(total >= max || total <= min);
                }
            }
            assert!(<$ty>::checked_dot(&xs, &ys[..1], mode).is_none());
        }
    };
}
dot_value_proof!(fx24_dot_value, Fx32<24>);
dot_value_proof!(dec2_dot_value, Dec32<2>);

/// The sums and dot products of the 64-bit types on two terms, every `i64`:
/// no panic. The sum is the 128-bit one where it fits. The value of the dot
/// product is the subject of `wide_dot_small` and of the oracle tests.
#[kani::proof]
fn wide_sum_dot_total() {
    let (a, b, c, d): (i64, i64, i64, i64) = (kani::any(), kani::any(), kani::any(), kani::any());
    let mode = any_mode();
    let xs = [Fx64::<32>::from_raw(a), Fx64::<32>::from_raw(c)];
    let ys = [Fx64::<32>::from_raw(b), Fx64::<32>::from_raw(d)];
    assert!(Fx64::checked_sum(&xs).map(Fx64::raw) == fit_i64(a as i128 + c as i128));
    let _ = Fx64::checked_dot(&xs, &ys, mode);
    let us = [Dec64::<9>::from_raw(a), Dec64::<9>::from_raw(c)];
    assert!(Dec64::checked_sum(&us).map(Dec64::raw) == fit_i64(a as i128 + c as i128));
}

/// The dot product of two pairs of 8-bit raw values, in eighths (`Fx64<3>`)
/// and in tenths (`Dec64<1>`): the exact sum rounded as the mode defines.
#[kani::proof]
fn wide_dot_small() {
    let (a, b, c, d): (i8, i8, i8, i8) = (kani::any(), kani::any(), kani::any(), kani::any());
    let total = (a as i128) * (b as i128) + (c as i128) * (d as i128);
    let mode = any_mode();
    let xs = [Fx64::<3>::from_raw(a as i64), Fx64::<3>::from_raw(c as i64)];
    let ys = [Fx64::<3>::from_raw(b as i64), Fx64::<3>::from_raw(d as i64)];
    let Some(p) = Fx64::checked_dot(&xs, &ys, mode) else {
        unreachable!()
    };
    assert!(is_rounded_wide(total, 8, mode, p.raw() as i128));
    let us = [
        Dec64::<1>::from_raw(a as i64),
        Dec64::<1>::from_raw(c as i64),
    ];
    let vs = [
        Dec64::<1>::from_raw(b as i64),
        Dec64::<1>::from_raw(d as i64),
    ];
    let Some(p) = Dec64::checked_dot(&us, &vs, mode) else {
        unreachable!()
    };
    assert!(is_rounded_wide(total, 10, mode, p.raw() as i128));
}

/// `a * b + c` on the 32-bit types, every triple of `i32` and every mode:
/// no panic; the checked value is the saturating one; and a result inside
/// the range is the exact sum `a * b + c * ONE` over `ONE`, rounded as the
/// mode defines: one rounding, of the sum.
macro_rules! mul_add_value_proof {
    ($name:ident, $ty:ty) => {
        #[kani::proof]
        fn $name() {
            let (a, b, c): (i32, i32, i32) = (kani::any(), kani::any(), kani::any());
            let mode = any_mode();
            let (x, y, z) = (<$ty>::from_raw(a), <$ty>::from_raw(b), <$ty>::from_raw(c));
            let one = <$ty>::ONE.raw() as i64;
            let sum = (a as i64) * (b as i64) + (c as i64) * one;
            let clamped = x.saturating_mul_add(y, z, mode).raw();
            match x.checked_mul_add(y, z, mode) {
                Some(v) => {
                    assert!(v.raw() == clamped);
                    assert!(is_rounded_wide(
                        sum as i128,
                        one as i128,
                        mode,
                        v.raw() as i128
                    ));
                }
                None => assert!(clamped == if sum < 0 { i32::MIN } else { i32::MAX }),
            }
        }
    };
}
mul_add_value_proof!(fx24_mul_add_value, Fx32<24>);
mul_add_value_proof!(dec2_mul_add_value, Dec32<2>);

/// `a * b + c` on the 64-bit types, every triple of `i64`: no panic, and
/// the two forms agree. The value is the subject of `wide_mul_add_small`
/// and of the oracle tests.
#[kani::proof]
fn wide_mul_add_total() {
    let (a, b, c): (i64, i64, i64) = (kani::any(), kani::any(), kani::any());
    let mode = any_mode();
    let (x, y, z) = (
        Fx64::<32>::from_raw(a),
        Fx64::<32>::from_raw(b),
        Fx64::<32>::from_raw(c),
    );
    let clamped = x.saturating_mul_add(y, z, mode).raw();
    match x.checked_mul_add(y, z, mode) {
        Some(v) => assert!(v.raw() == clamped),
        None => assert!(clamped == i64::MIN || clamped == i64::MAX),
    }
}

/// `a * b + c` on 8-bit raw values, in eighths (`Fx64<3>`) and in tenths
/// (`Dec64<1>`): the exact sum rounded as the mode defines.
#[kani::proof]
fn wide_mul_add_small() {
    let (a, b, c): (i8, i8, i8) = (kani::any(), kani::any(), kani::any());
    let (wa, wb, wc) = (a as i128, b as i128, c as i128);
    let mode = any_mode();
    let (x, y, z) = (
        Fx64::<3>::from_raw(a as i64),
        Fx64::<3>::from_raw(b as i64),
        Fx64::<3>::from_raw(c as i64),
    );
    let Some(p) = x.checked_mul_add(y, z, mode) else {
        unreachable!()
    };
    assert!(is_rounded_wide(wa * wb + wc * 8, 8, mode, p.raw() as i128));
    let (u, v, w) = (
        Dec64::<1>::from_raw(a as i64),
        Dec64::<1>::from_raw(b as i64),
        Dec64::<1>::from_raw(c as i64),
    );
    let Some(p) = u.checked_mul_add(v, w, mode) else {
        unreachable!()
    };
    assert!(is_rounded_wide(
        wa * wb + wc * 10,
        10,
        mode,
        p.raw() as i128
    ));
}

/// Fx32<24> divide, every pair of i32 operands: no panic, and `None` on a
/// zero divisor. The value of the quotient is the subject of
/// `fx24_div_value`.
#[kani::proof]
fn fx24_div_total() {
    let (a, b): (i32, i32) = (kani::any(), kani::any());
    let q = Fx32::<24>::from_raw(a).checked_div(Fx32::from_raw(b), any_mode());
    if b == 0 {
        assert!(q.is_none());
    }
}

/// Fx32 add, sub, neg and abs never panic and agree with each other.
#[kani::proof]
fn fx_add_sub_total() {
    let (a, b): (Fx32<24>, Fx32<24>) = (Fx32::from_raw(kani::any()), Fx32::from_raw(kani::any()));
    if let Some(s) = a.checked_add(b) {
        assert!(s == a.saturating_add(b));
    }
    if let Some(d) = a.checked_sub(b) {
        assert!(d == a.saturating_sub(b));
    }
    assert!(a.checked_neg().is_none() == (a == Fx32::MIN));
    assert!(a.checked_abs().is_none() == (a == Fx32::MIN));
    assert!((a < b) == (a.raw() < b.raw()));
}

/// The decimal value shown for a binary one, every i32: no panic at the
/// largest scaling (nine digits) and at the largest shift; within one unit
/// of the last digit on the side of a directed mode and half a unit for a
/// nearest mode, and exact when the digits
/// cover the fractional bits.
#[kani::proof]
fn fx_display_bound() {
    let raw: i32 = kani::any();
    let mode = any_mode();
    // 30 fractional bits into nine digits: err in units of 10^-9 * 2^-30.
    let shown = Fx32::<30>::from_raw(raw).display::<9>(mode).scaled();
    let exact = (raw as i64) * 1_000_000_000;
    // |shown| <= 2 * 10^9 + 1, so the shift stays within 2^62.
    let err = (shown << 30) - exact;
    let step = 1i64 << 30;
    match mode {
        Rounding::Floor => assert!(-step < err && err <= 0),
        Rounding::Ceil => assert!(0 <= err && err < step),
        Rounding::Trunc if raw >= 0 => assert!(-step < err && err <= 0),
        Rounding::Trunc => assert!(0 <= err && err < step),
        _ => assert!(-step / 2 <= err && err <= step / 2),
    }
    // Eight fractional bits fit in nine digits: exact.
    let shown = Fx32::<8>::from_raw(raw).display::<9>(mode).scaled();
    assert!(shown * 256 == (raw as i64) * 1_000_000_000);
    // Whole numbers with nine digits: the widest value held.
    let shown = Fx32::<0>::from_raw(raw).display::<9>(mode).scaled();
    assert!(shown == (raw as i64) * 1_000_000_000);
}

/// The Euclidean quotient and remainder, for every pair of raw values: no
/// panic; the remainder is `None` only for a zero divisor and lies in
/// `[0, |b|)`; the quotient is `None` also for `MIN` by `-1`, where the
/// remainder is 0. The operations work on the raw integers, so one format
/// stands for all.
macro_rules! euclid_range_proof {
    ($name:ident, $ty:ty, $raw:ty) => {
        #[kani::proof]
        fn $name() {
            let (a, b): ($raw, $raw) = (kani::any(), kani::any());
            let (x, y) = (<$ty>::from_raw(a), <$ty>::from_raw(b));
            let (q, r) = (x.checked_div_euclid(y), x.checked_rem_euclid(y));
            assert!(r.is_none() == (b == 0));
            assert!(q.is_none() == (b == 0 || (a == <$raw>::MIN && b == -1)));
            if let Some(r) = r {
                assert!(0 <= r.raw() && r.raw().unsigned_abs() < b.unsigned_abs());
                assert!(q.is_some() || r.raw() == 0);
            }
        }
    };
}
euclid_range_proof!(dec32_euclid_range, Dec32<2>, i32);
euclid_range_proof!(dec64_euclid_range, Dec64<4>, i64);

/// The definition itself, `a = q * b + r`, for every pair of 8-bit values.
/// A product checked against a division is beyond the solver on wider
/// operands; the oracle tests compare the whole range with 128-bit
/// integers.
macro_rules! euclid_identity_proof {
    ($name:ident, $ty:ty, $raw:ty) => {
        #[kani::proof]
        fn $name() {
            let (a, b) = (kani::any::<i8>() as $raw, kani::any::<i8>() as $raw);
            kani::assume(b != 0);
            let (x, y) = (<$ty>::from_raw(a), <$ty>::from_raw(b));
            let (Some(q), Some(r)) = (x.checked_div_euclid(y), x.checked_rem_euclid(y)) else {
                unreachable!()
            };
            assert!(q * b + r.raw() == a);
        }
    };
}
euclid_identity_proof!(dec32_euclid_identity, Dec32<2>, i32);
euclid_identity_proof!(dec64_euclid_identity, Dec64<4>, i64);
/// The fractional part is the remainder of the division towards zero: below
/// one unit in magnitude, of the sign of the value or zero, and the value
/// less it is a whole number of units. No other value has the three
/// properties, so this fixes the result for every raw value.
macro_rules! fract_proof {
    ($name:ident, $ty:ty, $raw:ty) => {
        #[kani::proof]
        fn $name() {
            let raw: $raw = kani::any();
            let one = <$ty>::ONE.raw() as i128;
            let f = <$ty>::from_raw(raw).fract().raw() as i128;
            assert!(-one < f && f < one);
            assert!(f == 0 || (f < 0) == (raw < 0));
            assert!((raw as i128 - f) % one == 0);
        }
    };
}
fract_proof!(dec32_fract_exact, Dec32<2>, i32);
fract_proof!(fx32_fract_exact, Fx32<24>, i32);
fract_proof!(fx64_fract_exact, Fx64<40>, i64);

/// The same three properties for the 64-bit decimal, whose fractional part
/// goes through the multiplication by a reciprocal of `10^D`: the solver
/// follows it for every value that fits 32 bits, not for every `i64`. The
/// oracle tests compare the whole range with the 128-bit remainder.
#[kani::proof]
fn dec64_fract_exact() {
    let raw = kani::any::<i32>() as i64;
    let f = Dec64::<4>::from_raw(raw).fract().raw();
    assert!(-10_000 < f && f < 10_000);
    assert!(f == 0 || (f < 0) == (raw < 0));
    assert!((raw - f) % 10_000 == 0);
}

/// Dec32<2> display rounding: no panic and `|result| <= |raw|`.
#[kani::proof]
fn dec2_round_to_int_bounded() {
    let raw: i32 = kani::any();
    let r = Dec32::<2>::from_raw(raw).round_to_int(any_mode()) as i64;
    let a = (raw as i64).abs();
    assert!(-a <= r && r <= a);
}

/// Checked/saturating add and sub never panic and agree with each other.
#[kani::proof]
fn dec_add_sub_total() {
    let (a, b): (Dec32<2>, Dec32<2>) = (Dec32::from_raw(kani::any()), Dec32::from_raw(kani::any()));
    if let Some(s) = a.checked_add(b) {
        assert!(s == a.saturating_add(b));
    }
    if let Some(d) = a.checked_sub(b) {
        assert!(d == a.saturating_sub(b));
    }
    assert!(a.checked_neg().is_none() == (a == Dec32::MIN));
    assert!(a.checked_abs().is_none() == (a == Dec32::MIN));
    assert!((a < b) == (a.raw() < b.raw()));
}

/// Sign and ordering helpers of one type, for every raw value (every pair,
/// and every mode for the mean), against arithmetic on a wider integer: the
/// sign and the two predicates; the clamped negation and absolute value;
/// the distance, `Some` exactly when it fits and then exact, and its clamped
/// form; the mean, exact when the sum is even and otherwise the neighbour of
/// the half-way point that the mode names, never outside the operands.
macro_rules! sign_ordering_proof {
    ($name:ident, $ty:ty, $int:ty, $wide:ty) => {
        #[kani::proof]
        fn $name() {
            let (a, b): ($int, $int) = (kani::any(), kani::any());
            let (x, y) = (<$ty>::from_raw(a), <$ty>::from_raw(b));
            let (wa, wb) = (a as $wide, b as $wide);
            let (min, max) = (<$int>::MIN as $wide, <$int>::MAX as $wide);

            assert!(x.signum() == (a > 0) as $int - (a < 0) as $int);
            assert!(x.is_zero() == (a == 0));
            assert!(x.is_negative() == (a < 0));
            let neg = x.saturating_neg().raw() as $wide;
            assert!(neg == if a == <$int>::MIN { max } else { -wa });
            let abs = x.saturating_abs().raw() as $wide;
            assert!(
                abs == if a == <$int>::MIN {
                    max
                } else if a < 0 {
                    -wa
                } else {
                    wa
                }
            );

            let dist = if wa >= wb { wa - wb } else { wb - wa };
            match x.checked_abs_diff(y) {
                Some(d) => assert!(d.raw() as $wide == dist),
                None => assert!(dist > max),
            }
            let clamped = x.saturating_abs_diff(y).raw() as $wide;
            assert!(clamped == if dist > max { max } else { dist });

            let mode = any_mode();
            let m = x.midpoint(y, mode).raw() as $wide;
            let (sum, twice) = (wa + wb, 2 * m);
            assert!(min <= m && m <= max);
            assert!((wa <= m && m <= wb) || (wb <= m && m <= wa));
            if sum % 2 == 0 {
                assert!(twice == sum);
            } else {
                assert!(twice == sum - 1 || twice == sum + 1);
                match mode {
                    Rounding::Floor => assert!(twice < sum),
                    Rounding::Ceil | Rounding::NearestTiesUp => assert!(twice > sum),
                    Rounding::Trunc if sum > 0 => assert!(twice < sum),
                    Rounding::Trunc => assert!(twice > sum),
                    Rounding::NearestTiesAway if sum > 0 => assert!(twice > sum),
                    Rounding::NearestTiesAway => assert!(twice < sum),
                    Rounding::NearestTiesEven => assert!(m % 2 == 0),
                }
            }
        }
    };
}
sign_ordering_proof!(dec32_sign_ordering, Dec32<2>, i32, i64);
sign_ordering_proof!(fx32_sign_ordering, Fx32<24>, i32, i64);
sign_ordering_proof!(dec64_sign_ordering, Dec64<2>, i64, i128);
sign_ordering_proof!(fx64_sign_ordering, Fx64<24>, i64, i128);

/// Dec32<2> from an integer: `Some` exactly when `int * 100` fits, and then
/// exact.
#[kani::proof]
fn dec2_from_int_exact() {
    let int: i32 = kani::any();
    let wide = (int as i64) * 100;
    match Dec32::<2>::checked_from_int(int) {
        Some(d) => assert!(d.raw() as i64 == wide),
        None => assert!(wide > i32::MAX as i64 || wide < i32::MIN as i64),
    }
}

/// Dec32<2> times an integer: `Some` exactly when the product fits.
#[kani::proof]
fn dec2_mul_int_exact() {
    let (raw, k): (i32, i32) = (kani::any(), kani::any());
    let wide = (raw as i64) * (k as i64);
    match Dec32::<2>::from_raw(raw).checked_mul_int(k) {
        Some(d) => assert!(d.raw() as i64 == wide),
        None => assert!(wide > i32::MAX as i64 || wide < i32::MIN as i64),
    }
}

/// Dec32<2> divided by an integer: no panic; `None` exactly for a zero
/// divisor and for `MIN / -1`; otherwise the magnitude of the quotient is at
/// most that of the dividend.
#[kani::proof]
fn dec2_div_int_total() {
    let (raw, k): (i32, i32) = (kani::any(), kani::any());
    let q = Dec32::<2>::from_raw(raw).checked_div_int(k, any_mode());
    assert!(q.is_none() == (k == 0 || (raw == i32::MIN && k == -1)));
    if let Some(q) = q {
        let (a, b) = ((raw as i64).abs(), (q.raw() as i64).abs());
        assert!(b <= a);
    }
}

/// Dec32<2> -> Dec32<4> is exact when it fits; Dec32<4> -> Dec32<2> always
/// fits, with the error bound of the mode.
#[kani::proof]
fn dec_rescale_2_4() {
    let raw: i32 = kani::any();
    let up: Option<Dec32<4>> = Dec32::<2>::from_raw(raw).checked_rescale(any_mode());
    let wide = (raw as i64) * 100;
    match up {
        Some(d) => assert!(d.raw() as i64 == wide),
        None => assert!(wide > i32::MAX as i64 || wide < i32::MIN as i64),
    }
    let mode = any_mode();
    let down: Option<Dec32<2>> = Dec32::<4>::from_raw(raw).checked_rescale(mode);
    match down {
        Some(d) => {
            let err = (d.raw() as i64) * 100 - raw as i64;
            match mode {
                Rounding::Floor => assert!(-100 < err && err <= 0),
                Rounding::Ceil => assert!(0 <= err && err < 100),
                // Towards zero: never the larger magnitude.
                Rounding::Trunc if raw >= 0 => assert!(-100 < err && err <= 0),
                Rounding::Trunc => assert!(0 <= err && err < 100),
                _ => assert!(-50 <= err && err <= 50),
            }
        }
        None => assert!(false),
    }
}

/// `div_round` meets the definition of each rounding mode for every 8-bit
/// dividend and every non-zero 8-bit divisor, negative divisors included.
/// (The 64-bit behaviour is covered by `div_round_total`, the tests and the
/// conversion harnesses.)
#[kani::proof]
fn div_round_spec_8() {
    let n = kani::any::<i8>() as i64;
    let d = kani::any::<i8>() as i64;
    kani::assume(d != 0);
    let mode = any_mode();
    let q = match div_round(n, d, mode) {
        Some(q) => q,
        None => {
            assert!(false);
            return;
        }
    };
    // Same quotient with a positive divisor: n/d = (-n)/(-d).
    let (n, d) = if d < 0 { (-n, -d) } else { (n, d) };
    let err = n - q * d; // (n/d - q) * d
    match mode {
        Rounding::Floor => assert!(0 <= err && err < d),
        Rounding::Ceil => assert!(-d < err && err <= 0),
        Rounding::Trunc => {
            assert!(-d < err && err < d);
            assert!(err == 0 || (err < 0) == (n < 0));
        }
        Rounding::NearestTiesAway => {
            assert!(-d <= 2 * err && 2 * err <= d);
            // On a tie the result is the one further from zero.
            if 2 * err == d {
                assert!(n < 0);
            }
            if 2 * err == -d {
                assert!(n > 0);
            }
        }
        Rounding::NearestTiesEven => {
            assert!(-d <= 2 * err && 2 * err <= d);
            if 2 * err == d || 2 * err == -d {
                assert!(q % 2 == 0);
            }
        }
        // On a tie the result is the upper one: the error is never +d/2.
        Rounding::NearestTiesUp => assert!(-d <= 2 * err && 2 * err < d),
    }
}

/// The definition of each rounding mode, for a result `v` and the exact
/// value `tq + srem / d` with `d > 0`: `tq` is the quotient truncated
/// towards zero and `srem`, of the sign of the value and below `d` in
/// magnitude, the remainder. `err` is `(exact - v) * d`, as `n - v * d` in
/// `div_round_spec_8`; `v` is at most one from `tq`, so no product is needed.
fn assert_rounded(v: i128, tq: i128, srem: i128, d: i128, mode: Rounding) {
    let step = tq - v;
    assert!(-1 <= step && step <= 1);
    let err = match step {
        -1 => srem - d,
        0 => srem,
        _ => srem + d,
    };
    let negative = srem < 0;
    match mode {
        Rounding::Floor => assert!(0 <= err && err < d),
        Rounding::Ceil => assert!(-d < err && err <= 0),
        Rounding::Trunc => {
            assert!(-d < err && err < d);
            assert!(err == 0 || (err < 0) == negative);
        }
        Rounding::NearestTiesAway => {
            assert!(-d <= 2 * err && 2 * err <= d);
            // On a tie the result is the one further from zero.
            if 2 * err == d {
                assert!(negative);
            }
            if 2 * err == -d {
                assert!(!negative);
            }
        }
        Rounding::NearestTiesEven => {
            assert!(-d <= 2 * err && 2 * err <= d);
            if 2 * err == d || 2 * err == -d {
                assert!(v % 2 == 0);
            }
        }
        // On a tie the result is the upper one: the error is never +d/2.
        Rounding::NearestTiesUp => assert!(-d <= 2 * err && 2 * err < d),
    }
}

/// The quotient and the remainder that the models of the division below
/// last gave. Atomics, as the crate forbids `unsafe`; the harnesses are
/// single-threaded.
static QUOT_I64: AtomicI64 = AtomicI64::new(0);
static REM_I64: AtomicI64 = AtomicI64::new(0);
static QUOT_U64: AtomicU64 = AtomicU64::new(0);
static REM_U64: AtomicU64 = AtomicU64::new(0);

/// A model of `i64::checked_div` by a positive divisor: any `t` that the
/// truncated quotient `n / d` can be. Only what the rounding relies on is
/// kept: `t = n` for `d = 1`, and `|t| <= 2^62` for `d >= 2`.
#[allow(dead_code, reason = "reached through `kani::stub` only")]
fn checked_div_model(n: i64, d: i64) -> Option<i64> {
    assert!(d > 0);
    let t: i64 = kani::any();
    kani::assume(if d == 1 {
        t == n
    } else {
        -(1i64 << 62) <= t && t <= 1i64 << 62
    });
    QUOT_I64.store(t, Ordering::Relaxed);
    Some(t)
}

/// A model of `i64::checked_rem` by a positive divisor: any `rem` that
/// `n % d` can be, below `d` in magnitude and of the sign of `n`.
#[allow(dead_code, reason = "reached through `kani::stub` only")]
fn checked_rem_model(n: i64, d: i64) -> Option<i64> {
    assert!(d > 0);
    let rem: i64 = kani::any();
    kani::assume(-d < rem && rem < d);
    kani::assume(rem == 0 || (rem < 0) == (n < 0));
    REM_I64.store(rem, Ordering::Relaxed);
    Some(rem)
}

/// A model of `u64::checked_div` on the magnitudes of two i64, the divisor
/// not zero: any `q` that `un / ud` can be, at most `2^63`, `un` itself for
/// `ud = 1` and at most `2^62` for `ud >= 2`.
#[allow(dead_code, reason = "reached through `kani::stub` only")]
fn checked_div_u_model(un: u64, ud: u64) -> Option<u64> {
    assert!(ud >= 1 && ud <= 1 << 63 && un <= 1 << 63);
    let q: u64 = kani::any();
    kani::assume(if ud == 1 { q == un } else { q <= 1 << 62 });
    QUOT_U64.store(q, Ordering::Relaxed);
    Some(q)
}

/// A model of `u64::checked_rem`: any `r` below the divisor, zero for a
/// zero dividend.
#[allow(dead_code, reason = "reached through `kani::stub` only")]
fn checked_rem_u_model(un: u64, ud: u64) -> Option<u64> {
    assert!(ud >= 1);
    let r: u64 = kani::any();
    kani::assume(r < ud && r <= un);
    REM_U64.store(r, Ordering::Relaxed);
    Some(r)
}

/// `div_round` meets the definition of each rounding mode on top of the
/// division of the language, for every i64 dividend, every non-zero i64
/// divisor and every quotient and remainder that division can give. The
/// division is replaced by a model that answers any pair within what the
/// language guarantees: `n = t * d + rem` with `|rem| < |d|` and `rem` of
/// the sign of `n`, of which the rounding uses the bounds stated on the
/// models. The harness then checks the result against the pair. `None`
/// exactly for the one quotient that leaves an i64, `2^63`.
#[kani::proof]
#[kani::stub(i64::checked_div, checked_div_model)]
#[kani::stub(i64::checked_rem, checked_rem_model)]
#[kani::stub(u64::checked_div, checked_div_u_model)]
#[kani::stub(u64::checked_rem, checked_rem_u_model)]
fn div_round_rounding() {
    let (n, d): (i64, i64) = (kani::any(), kani::any());
    kani::assume(d != 0);
    let mode = any_mode();
    let got = div_round(n, d, mode);
    if d > 0 {
        let (t, rem) = (
            QUOT_I64.load(Ordering::Relaxed),
            REM_I64.load(Ordering::Relaxed),
        );
        match got {
            Some(v) => assert_rounded(v as i128, t as i128, rem as i128, d as i128, mode),
            None => assert!(false),
        }
    } else {
        // The magnitudes are divided; the quotient has the sign of -n.
        let (q, r) = (
            QUOT_U64.load(Ordering::Relaxed),
            REM_U64.load(Ordering::Relaxed),
        );
        let (tq, srem) = if n > 0 {
            (-(q as i128), -(r as i128))
        } else {
            (q as i128, r as i128)
        };
        match got {
            Some(v) => assert_rounded(v as i128, tq, srem, d.unsigned_abs() as i128, mode),
            None => assert!(n < 0 && q == 1 << 63 && r == 0),
        }
    }
}

/// What the model of `div_round` below was last called with, the quotient
/// it gave, and the number of calls. Atomics, as the crate forbids `unsafe`;
/// the harnesses are single-threaded.
static DIV_NUM: AtomicI64 = AtomicI64::new(0);
static DIV_DEN: AtomicI64 = AtomicI64::new(0);
static DIV_MODE: AtomicU8 = AtomicU8::new(0);
static DIV_QUOTIENT: AtomicI64 = AtomicI64::new(0);
static DIV_CALLS: AtomicU8 = AtomicU8::new(0);

/// Record a call of a model and give its quotient: any i64.
#[allow(dead_code, reason = "reached through `kani::stub` only")]
fn div_record(num: i64, den: i64, mode: Rounding) -> i64 {
    let v: i64 = kani::any();
    DIV_NUM.store(num, Ordering::Relaxed);
    DIV_DEN.store(den, Ordering::Relaxed);
    DIV_MODE.store(mode as u8, Ordering::Relaxed);
    DIV_QUOTIENT.store(v, Ordering::Relaxed);
    DIV_CALLS.store(DIV_CALLS.load(Ordering::Relaxed) + 1, Ordering::Relaxed);
    v
}

/// A model of `div_round` for the harnesses that state which division an
/// operation performs: `None` where `div_round` is, otherwise any i64, with
/// the call recorded. A harness that holds for every quotient this can give
/// holds for the one `div_round` gives, whose value is the subject of
/// `div_round_rounding`.
#[allow(dead_code, reason = "reached through `kani::stub` only")]
fn div_round_model(num: i64, den: i64, mode: Rounding) -> Option<i64> {
    if den == 0 || (num == i64::MIN && den == -1) {
        return None;
    }
    Some(div_record(num, den, mode))
}

/// The same for `div_round_pos`, whose divisor is positive.
#[allow(dead_code, reason = "reached through `kani::stub` only")]
fn div_round_pos_model(n: i64, d: i64, mode: Rounding) -> i64 {
    assert!(d > 0);
    div_record(n, d, mode)
}

/// The one call recorded since `calls` calls: dividend, divisor, mode and
/// the quotient given. Fails if the models were not called exactly once
/// more.
fn div_call(calls: u8, mode: Rounding) -> (i64, i64, i64) {
    assert!(DIV_CALLS.load(Ordering::Relaxed) == calls + 1);
    assert!(DIV_MODE.load(Ordering::Relaxed) == mode as u8);
    (
        DIV_NUM.load(Ordering::Relaxed),
        DIV_DEN.load(Ordering::Relaxed),
        DIV_QUOTIENT.load(Ordering::Relaxed),
    )
}

/// `Some(v)` for a `v` inside an i32.
fn fit_i32(v: i64) -> Option<i64> {
    if i32::MIN as i64 <= v && v <= i32::MAX as i64 {
        Some(v)
    } else {
        None
    }
}

/// The quotient of two Fx32<24>, every pair of i32 operands and every mode:
/// one call of `div_round`, on the dividend scaled by `2^24`, exactly, and
/// the divisor, in the mode asked; the result is its quotient, `None` in
/// the checked form exactly when that leaves an i32, the nearest bound in
/// the saturating form. With `div_round_rounding`, this
/// is the exact quotient rounded per mode.
#[kani::proof]
#[kani::stub(div_round, div_round_model)]
fn fx24_div_value() {
    let (a, b): (i32, i32) = (kani::any(), kani::any());
    kani::assume(b != 0);
    let mode = any_mode();
    let (x, y) = (Fx32::<24>::from_raw(a), Fx32::<24>::from_raw(b));
    let saturating: bool = kani::any();
    let got = if saturating {
        x.saturating_div(y, mode)
    } else {
        x.checked_div(y, mode)
    };
    // |a| * 2^24 <= 2^55: the model is called once, and gives a quotient.
    let (n, d, v) = div_call(0, mode);
    assert!(n == (a as i64) << 24 && d == b as i64);
    let want = if saturating {
        Some(sat_i32(v) as i64)
    } else {
        fit_i32(v)
    };
    assert!(got.map(|q| q.raw() as i64) == want);
}

/// The same for two Dec32<2>: the dividend scaled by `10^2`.
#[kani::proof]
#[kani::stub(div_round, div_round_model)]
fn dec2_div_value() {
    let (a, b): (i32, i32) = (kani::any(), kani::any());
    kani::assume(b != 0);
    let mode = any_mode();
    let got = Dec32::<2>::from_raw(a).checked_div(Dec32::<2>::from_raw(b), mode);
    let (n, d, v) = div_call(0, mode);
    assert!(n == a as i64 * 100 && d == b as i64);
    assert!(got.map(|q| q.raw() as i64) == fit_i32(v));
}

/// The reciprocal, every non-zero i32 raw value and every mode: one call of
/// `div_round`, on the square of the scale (`2^48` for Fx32<24>, `10^4` for
/// Dec32<2>) and the raw value; `None` exactly when its quotient leaves an
/// i32.
#[kani::proof]
#[kani::stub(div_round, div_round_model)]
fn recip_value() {
    let raw: i32 = kani::any();
    kani::assume(raw != 0);
    let mode = any_mode();
    let got = Fx32::<24>::from_raw(raw).checked_recip(mode);
    let (n, d, v) = div_call(0, mode);
    assert!(n == 1i64 << 48 && d == raw as i64);
    assert!(got.map(|r| r.raw() as i64) == fit_i32(v));
    let got = Dec32::<2>::from_raw(raw).checked_recip(mode);
    let (n, d, v) = div_call(1, mode);
    assert!(n == 10_000 && d == raw as i64);
    assert!(got.map(|r| r.raw() as i64) == fit_i32(v));
}

/// The shift-based kernel is `div_round` by a power of two, for every i64
/// dividend, every shift it is used with (up to 62) and every mode.
#[kani::proof]
fn shr_round_is_div_round() {
    let n: i64 = kani::any();
    let k: u32 = kani::any();
    kani::assume(k <= 62);
    let mode = any_mode();
    assert!(Some(shr_round(n, k, mode)) == div_round(n, 1i64 << k, mode));
}

/// Fx32<24> from an integer: `Some` exactly for -128..=127, and then exact.
#[kani::proof]
fn fx24_from_int_exact() {
    let int: i32 = kani::any();
    match Fx32::<24>::checked_from_int(int) {
        Some(x) => assert!(-128 <= int && int <= 127 && x.raw() as i64 == (int as i64) * ONE_24),
        None => assert!(int < -128 || int > 127),
    }
}

/// Fx32<24> checked multiply is the saturating one wherever it is `Some`,
/// and `None` only where the saturating one clamps.
#[kani::proof]
fn fx24_checked_mul_consistent() {
    let (a, b): (Fx32<24>, Fx32<24>) = (Fx32::from_raw(kani::any()), Fx32::from_raw(kani::any()));
    let mode = any_mode();
    let sat = a.saturating_mul(b, mode);
    let prod = (a.raw() as i64) * (b.raw() as i64);
    let (floor, exact) = (prod >> 24, prod & (ONE_24 - 1) == 0);
    match a.checked_mul(b, mode) {
        Some(p) => assert!(p == sat),
        // The rounded product is floor or floor + 1: None needs it outside.
        None => assert!(
            floor < i32::MIN as i64
                || floor > i32::MAX as i64
                || (floor == i32::MAX as i64 && !exact)
        ),
    }
}

/// Fx32<24> to an integer: no panic, floor error below one unit, nearest
/// error at most half a unit.
#[kani::proof]
fn fx24_round_to_int_bound() {
    let raw: i32 = kani::any();
    let mode = any_mode();
    let err = (Fx32::<24>::from_raw(raw).round_to_int(mode) as i64) * ONE_24 - raw as i64;
    match mode {
        Rounding::Floor => assert!(-ONE_24 < err && err <= 0),
        Rounding::Ceil => assert!(0 <= err && err < ONE_24),
        // Towards zero: never the larger magnitude.
        Rounding::Trunc if raw >= 0 => assert!(-ONE_24 < err && err <= 0),
        Rounding::Trunc => assert!(0 <= err && err < ONE_24),
        _ => assert!(-ONE_24 / 2 <= err && err <= ONE_24 / 2),
    }
}

/// Fx32<16> -> Fx32<24> is exact when it fits; Fx32<24> -> Fx32<16> always
/// fits, with the error bound of the mode.
#[kani::proof]
fn fx_rescale_16_24() {
    let raw: i32 = kani::any();
    let up: Option<Fx32<24>> = Fx32::<16>::from_raw(raw).checked_rescale(any_mode());
    let wide = (raw as i64) << 8;
    match up {
        Some(x) => assert!(x.raw() as i64 == wide),
        None => assert!(wide > i32::MAX as i64 || wide < i32::MIN as i64),
    }
    let mode = any_mode();
    let down: Option<Fx32<16>> = Fx32::<24>::from_raw(raw).checked_rescale(mode);
    match down {
        Some(x) => {
            let err = ((x.raw() as i64) << 8) - raw as i64;
            match mode {
                Rounding::Floor => assert!(-256 < err && err <= 0),
                Rounding::Ceil => assert!(0 <= err && err < 256),
                // Towards zero: never the larger magnitude.
                Rounding::Trunc if raw >= 0 => assert!(-256 < err && err <= 0),
                Rounding::Trunc => assert!(0 <= err && err < 256),
                _ => assert!(-128 <= err && err <= 128),
            }
        }
        None => assert!(false),
    }
}

/// Fx32<16> * Fx32<24> -> Fx32<16>: no panic; the result lies between the
/// floor of the exact product and the next value up, both clamped.
#[kani::proof]
fn fx_mul_to_16_24_16_total() {
    let (a, b): (i32, i32) = (kani::any(), kani::any());
    let p: Fx32<16> =
        Fx32::<16>::from_raw(a).saturating_mul_to(Fx32::<24>::from_raw(b), any_mode());
    let floor = ((a as i64) * (b as i64)) >> 24;
    assert!(sat_i32(floor) <= p.raw() && p.raw() <= sat_i32(floor + 1));
}

/// Widening product Fx32<0> * Fx32<0> -> Fx32<24>, every pair of i32
/// operands (so products beyond i32 too): exact when it fits, clamped by
/// sign otherwise; the checked form is `Some` exactly when it fits.
#[kani::proof]
fn fx_mul_to_0_0_24_exact() {
    let (a, b): (i32, i32) = (kani::any(), kani::any());
    let (x, y) = (Fx32::<0>::from_raw(a), Fx32::<0>::from_raw(b));
    let mode = any_mode();
    let p: Fx32<24> = x.saturating_mul_to(y, mode);
    let c: Option<Fx32<24>> = x.checked_mul_to(y, mode);
    let prod = (a as i64) * (b as i64);
    if prod > 127 {
        assert!(p == Fx32::MAX && c.is_none());
    } else if prod < -128 {
        assert!(p == Fx32::MIN && c.is_none());
    } else {
        assert!(p.raw() as i64 == prod * ONE_24 && c == Some(p));
    }
}

/// Dec32<2> -> Fx32<24>, checked: `Some` exactly inside the Q8.24 range,
/// and then equal to the saturating conversion.
#[kani::proof]
fn dec2_checked_to_fx24() {
    let raw: i32 = kani::any();
    let mode = any_mode();
    let x = Dec32::<2>::from_raw(raw);
    match x.checked_to_fx::<24>(mode) {
        Some(fx) => assert!(-12_800 <= raw && raw < 12_800 && fx == x.saturating_to_fx(mode)),
        None => assert!(raw < -12_800 || raw >= 12_800),
    }
}

/// Fx32<24> -> Dec32<2>, checked: always `Some`, equal to the saturating
/// conversion.
#[kani::proof]
fn fx24_checked_to_dec2() {
    let x = Fx32::<24>::from_raw(kani::any());
    let mode = any_mode();
    assert!(x.checked_to_dec::<2>(mode) == Some(x.saturating_to_dec(mode)));
}

/// Fx32<0> -> Dec32<9>, checked: `Some` exactly for -2..=2.
#[kani::proof]
fn fx0_checked_to_dec9() {
    let raw: i32 = kani::any();
    let dec = Fx32::<0>::from_raw(raw).checked_to_dec::<9>(any_mode());
    match dec {
        Some(d) => assert!(-2 <= raw && raw <= 2 && d.raw() == raw * 1_000_000_000),
        None => assert!(raw < -2 || raw > 2),
    }
}

/// Fx32<24> times an integer: `Some` exactly when the product fits.
#[kani::proof]
fn fx24_mul_int_exact() {
    let (raw, k): (i32, i32) = (kani::any(), kani::any());
    let wide = (raw as i64) * (k as i64);
    match Fx32::<24>::from_raw(raw).checked_mul_int(k) {
        Some(x) => assert!(x.raw() as i64 == wide),
        None => assert!(wide > i32::MAX as i64 || wide < i32::MIN as i64),
    }
}

/// Fx32<24> divided by an integer: no panic; `None` exactly for a zero
/// divisor and for `MIN / -1`; otherwise the magnitude of the quotient is at
/// most that of the dividend.
#[kani::proof]
fn fx24_div_int_total() {
    let (raw, k): (i32, i32) = (kani::any(), kani::any());
    let q = Fx32::<24>::from_raw(raw).checked_div_int(k, any_mode());
    assert!(q.is_none() == (k == 0 || (raw == i32::MIN && k == -1)));
    if let Some(q) = q {
        let (a, b) = ((raw as i64).abs(), (q.raw() as i64).abs());
        assert!(b <= a);
    }
}

/// Fx32<16> * Fx32<24> -> Fx32<16>, checked: the saturating product
/// wherever it is `Some`, and `None` only where the saturating one clamps.
#[kani::proof]
fn fx_checked_mul_to_16_24_16() {
    let (a, b) = (
        Fx32::<16>::from_raw(kani::any()),
        Fx32::<24>::from_raw(kani::any()),
    );
    let mode = any_mode();
    let sat: Fx32<16> = a.saturating_mul_to(b, mode);
    let prod = (a.raw() as i64) * (b.raw() as i64);
    let (floor, exact) = (prod >> 24, prod & (ONE_24 - 1) == 0);
    match a.checked_mul_to::<24, 16>(b, mode) {
        Some(p) => assert!(p == sat),
        // The rounded product is floor or floor + 1: None needs it outside.
        None => assert!(
            floor < i32::MIN as i64
                || floor > i32::MAX as i64
                || (floor == i32::MAX as i64 && !exact)
        ),
    }
}

/// Fx32 division across formats, every pair of i32 operands: no panic on
/// either scaling path, and `None` on a zero divisor. As for `checked_div`,
/// the value of the quotient is checked by the tests only.
#[kani::proof]
fn fx_div_to_total() {
    let (a, b): (i32, i32) = (kani::any(), kani::any());
    let mode = any_mode();
    // Numerator scaled up by 2^60, the largest shift.
    let up: Option<Fx32<30>> = Fx32::<0>::from_raw(a).checked_div_to(Fx32::<30>::from_raw(b), mode);
    // Divisor scaled up by 2^30, the largest shift on that side.
    let down: Option<Fx32<0>> =
        Fx32::<30>::from_raw(a).checked_div_to(Fx32::<0>::from_raw(b), mode);
    // The working formats.
    let mid: Option<Fx32<16>> =
        Fx32::<24>::from_raw(a).checked_div_to(Fx32::<16>::from_raw(b), mode);
    if b == 0 {
        assert!(up.is_none() && down.is_none() && mid.is_none());
    }
}

/// The clamped quotient, every pair of i32 operands, on both scaling paths
/// and in a working format: no panic, and `None` exactly on a zero divisor.
/// The value is checked by the tests and, on a small domain, by
/// `fx_saturating_div_clamps`.
#[kani::proof]
fn fx_saturating_div_total() {
    let (a, b): (i32, i32) = (kani::any(), kani::any());
    let mode = any_mode();
    let up: Option<Fx32<30>> =
        Fx32::<0>::from_raw(a).saturating_div_to(Fx32::<30>::from_raw(b), mode);
    let down: Option<Fx32<0>> =
        Fx32::<30>::from_raw(a).saturating_div_to(Fx32::<0>::from_raw(b), mode);
    let mid = Fx32::<24>::from_raw(a).saturating_div(Fx32::<24>::from_raw(b), mode);
    assert!(up.is_none() == (b == 0));
    assert!(down.is_none() == (b == 0));
    assert!(mid.is_none() == (b == 0));
}

/// The clamped quotient against the checked one, every pair of 8-bit
/// operands, where the numerator is scaled by 2^60 and so leaves `i64` for
/// most of them: equal to the checked quotient when there is one; otherwise
/// the end of the range on the side of the sign of the quotient.
#[kani::proof]
fn fx_saturating_div_clamps() {
    let (a, b): (i8, i8) = (kani::any(), kani::any());
    let mode = any_mode();
    let end = if (a < 0) == (b < 0) {
        i32::MAX
    } else {
        i32::MIN
    };
    let (x, y) = (
        Fx32::<0>::from_raw(a as i32),
        Fx32::<30>::from_raw(b as i32),
    );
    let checked: Option<Fx32<30>> = x.checked_div_to(y, mode);
    let clamped: Option<Fx32<30>> = x.saturating_div_to(y, mode);
    match (checked, clamped) {
        (_, None) => assert!(b == 0),
        (Some(c), Some(s)) => assert!(b != 0 && c.raw() == s.raw()),
        (None, Some(s)) => assert!(b != 0 && a != 0 && s.raw() == end),
    }
}

/// Dec32 division across formats, every pair of i32 operands: no panic on
/// either scaling path, and `None` on a zero divisor. The value is the
/// subject of `dec2_div_value` in the working format, and checked by the
/// tests only in the others.
#[kani::proof]
fn dec_div_to_total() {
    let (a, b): (i32, i32) = (kani::any(), kani::any());
    let mode = any_mode();
    // Numerator scaled up by 10^18, the largest factor.
    let up: Option<Dec32<9>> =
        Dec32::<0>::from_raw(a).checked_div_to(Dec32::<9>::from_raw(b), mode);
    // Divisor scaled up by 10^9, the largest factor on that side.
    let down: Option<Dec32<0>> =
        Dec32::<9>::from_raw(a).checked_div_to(Dec32::<0>::from_raw(b), mode);
    // The working format.
    let mid = Dec32::<2>::from_raw(a).checked_div(Dec32::<2>::from_raw(b), mode);
    if b == 0 {
        assert!(up.is_none() && down.is_none() && mid.is_none());
    }
}

/// The product at one scale in Dec32<2>, for every pair and every mode: no
/// panic; a result lies within one step of the exact product (`err` is in
/// units of `10^-4`), on the side the mode prescribes; `None` only when the
/// exact product is outside the range; the clamped form is the checked one,
/// or the bound on the side of the product's sign.
#[kani::proof]
fn dec2_mul_bound() {
    let (a, b): (i32, i32) = (kani::any(), kani::any());
    let mode = any_mode();
    let (x, y) = (Dec32::<2>::from_raw(a), Dec32::<2>::from_raw(b));
    let prod = (a as i64) * (b as i64);
    let clamped = x.saturating_mul(y, mode).raw();
    match x.checked_mul(y, mode) {
        Some(p) => {
            assert!(clamped == p.raw());
            let err = (p.raw() as i64) * 100 - prod;
            match mode {
                Rounding::Floor => assert!(-100 < err && err <= 0),
                Rounding::Ceil => assert!(0 <= err && err < 100),
                Rounding::Trunc if prod >= 0 => assert!(-100 < err && err <= 0),
                Rounding::Trunc => assert!(0 <= err && err < 100),
                _ => assert!(-50 <= err && err <= 50),
            }
        }
        None => {
            assert!(prod > (i32::MAX as i64) * 100 || prod < (i32::MIN as i64) * 100);
            assert!(clamped == if prod > 0 { i32::MAX } else { i32::MIN });
        }
    }
}

/// Dec32<2> * Dec32<2> -> Dec32<2>: no panic; a result lies within one
/// step of the exact product (`err` is in units of `10^-4`), on the side
/// the mode prescribes; `None` only when the exact product is itself
/// outside the range.
#[kani::proof]
fn dec2_mul_to_bound() {
    let (a, b): (i32, i32) = (kani::any(), kani::any());
    let mode = any_mode();
    let p: Option<Dec32<2>> = Dec32::<2>::from_raw(a).checked_mul_to(Dec32::<2>::from_raw(b), mode);
    let prod = (a as i64) * (b as i64);
    if p.is_none() {
        // A rounded quotient beyond the range means prod / 100 is beyond it.
        assert!(prod > (i32::MAX as i64) * 100 || prod < (i32::MIN as i64) * 100);
    }
    if let Some(p) = p {
        let err = (p.raw() as i64) * 100 - prod;
        match mode {
            Rounding::Floor => assert!(-100 < err && err <= 0),
            Rounding::Ceil => assert!(0 <= err && err < 100),
            // Towards zero: never the larger magnitude.
            Rounding::Trunc if prod >= 0 => assert!(-100 < err && err <= 0),
            Rounding::Trunc => assert!(0 <= err && err < 100),
            _ => assert!(-50 <= err && err <= 50),
        }
    }
}

/// Dec32<0> * Dec32<0> -> Dec32<2>, the exact widening path, including
/// products beyond `i32`: `Some` exactly when `a * b * 100` fits, and then
/// exact.
#[kani::proof]
fn dec_mul_to_0_0_2_exact() {
    let (a, b): (i32, i16) = (kani::any(), kani::any());
    let p: Option<Dec32<2>> =
        Dec32::<0>::from_raw(a).checked_mul_to(Dec32::<0>::from_raw(b as i32), any_mode());
    let wide = (a as i64) * (b as i64) * 100;
    match p {
        Some(p) => assert!(p.raw() as i64 == wide),
        None => assert!(wide > i32::MAX as i64 || wide < i32::MIN as i64),
    }
}

/// Where a number goes in a field, every length, width, zero flag and
/// alignment: no overflow; the fill, the zeros and the number make the
/// width, or nothing is added to a number that is already as long. The
/// zero flag puts everything between the sign and the digits and overrides
/// the alignment; otherwise the fill is after the number on the left,
/// before it on the right and when no alignment is asked, and split with
/// the odd unit after the number in the centre.
#[kani::proof]
fn display_field_total() {
    use core::fmt::Alignment::{Center, Left, Right};
    let (len, width): (usize, Option<usize>) = (kani::any(), kani::any());
    let zero: bool = kani::any();
    let align = match kani::any::<u8>() % 4 {
        0 => None,
        1 => Some(Left),
        2 => Some(Center),
        _ => Some(Right),
    };
    let (before, zeros, after) = field(len, width, zero, align);
    let wanted = match width {
        Some(width) if width > len => width,
        _ => len,
    };
    let total = before as u128 + zeros as u128 + len as u128 + after as u128;
    assert!(total == wanted as u128);
    if zero {
        assert!(before == 0 && after == 0);
    } else {
        assert!(zeros == 0);
        match align {
            Some(Left) => assert!(before == 0),
            Some(Center) => assert!(before <= after && after - before <= 1),
            Some(Right) | None => assert!(after == 0),
        }
    }
}

/// The number of decimal digits, every `u64`: between 1 and 20, and the
/// value lies between the two powers of ten that the count names.
#[kani::proof]
#[kani::unwind(21)]
fn decimal_len_total() {
    let x: u64 = kani::any();
    let len = decimal_len_64(x);
    assert!(1 <= len && len <= 20);
    // 10^len > x, read without overflow at len = 20.
    match 10u64.checked_pow(len as u32) {
        Some(above) => assert!(x < above),
        None => assert!(len == 20),
    }
    assert!(len == 1 || x >= 10u64.pow(len as u32 - 1));
}

/// The name that `Debug` writes before a value, every `u64` parameter: no
/// panic and no write outside the buffer; the text is the name, `<`, the
/// decimal digits of the parameter and `>`, and nothing else. (The bytes
/// are read before `core::str::from_utf8` checks them: they are ASCII.)
#[kani::proof]
#[kani::unwind(21)]
fn type_name_total() {
    let param: u64 = kani::any();
    let name = TypeName::new("Fx32", &[param]);
    let text = name.as_bytes();
    let mut digits = 1;
    let mut rest = param;
    while rest >= 10 {
        rest /= 10;
        digits += 1;
    }
    assert!(text.len() == 6 + digits);
    assert!(text[0] == b'F' && text[3] == b'2' && text[4] == b'<');
    assert!(text[text.len() - 1] == b'>');
    // The last digit, and the first one, which is never a zero padding.
    assert!(text[text.len() - 2] == b'0' + (param % 10) as u8);
    assert!(text[5] == b'0' + rest as u8);
}

/// Parsing never panics and never reads out of bounds, for every text of
/// up to four bytes; an accepted text is at least one character long.
#[kani::proof]
#[kani::unwind(6)]
fn dec2_parse_total() {
    let bytes: [u8; 4] = kani::any();
    let len: usize = kani::any();
    kani::assume(len <= 4);
    if let Some(head) = bytes.get(..len) {
        if let Ok(text) = core::str::from_utf8(head) {
            let parsed = Dec32::<2>::parse(text);
            if len == 0 {
                assert!(parsed.is_err());
            }
        }
    }
}

/// The square-root kernel on 16-bit radicands: the remainder identity and
/// the definition of the floor root, with no panic. (Radicands up to
/// `u64::MAX` are covered by the unit tests `isqrt_rem_table` and
/// `isqrt_rem_large`.)
#[kani::proof]
#[kani::unwind(34)]
fn isqrt_rem_definition() {
    let n = kani::any::<u16>() as u64;
    let (q, rem) = isqrt_rem(n);
    assert!(q < 256);
    assert!(q * q + rem == n);
    assert!(rem <= 2 * q);
}

/// The same identity on radicands up to 2^61, the largest the two types
/// form: sixteen free bits placed at the top, so that the upper iterations of
/// the loop are exercised.
#[kani::proof]
#[kani::unwind(34)]
fn isqrt_rem_high_radicands() {
    let n = (kani::any::<u16>() as u64) << 45;
    let (q, rem) = isqrt_rem(n);
    assert!(q < 1 << 31);
    assert!(q as u128 * q as u128 + rem as u128 == n as u128);
    assert!(rem <= 2 * q);
}

/// The same identity where both loops act: eight free bits in each word,
/// so the steps on the high words hand a remainder and a root to the steps
/// on the whole value.
#[kani::proof]
#[kani::unwind(34)]
fn isqrt_rem_two_words() {
    let n = (kani::any::<u8>() as u64) << 32 | kani::any::<u8>() as u64;
    let (q, rem) = isqrt_rem(n);
    assert!(q < 1 << 20);
    assert!(q * q + rem == n);
    assert!(rem <= 2 * q);
}

/// Fx32<8> square root on 16-bit raw values: `None` exactly for negatives;
/// otherwise the result is the correctly rounded root in every mode (checked
/// by squaring). A small format keeps the squares within the solver's reach;
/// the method differs between formats only by the shift.
#[kani::proof]
#[kani::unwind(34)]
fn fx8_sqrt_correctly_rounded() {
    let raw = kani::any::<i16>() as i32;
    let mode = any_mode();
    let got = Fx32::<8>::from_raw(raw).checked_sqrt(mode);
    if raw < 0 {
        assert!(got.is_none());
        return;
    }
    let r = got.unwrap().raw() as i64;
    let n = (raw as i64) << 8;
    assert!(r >= 0);
    match mode {
        Rounding::Floor | Rounding::Trunc => assert!(r * r <= n && n < (r + 1) * (r + 1)),
        Rounding::Ceil => assert!(n <= r * r && (r == 0 || (r - 1) * (r - 1) < n)),
        _ => assert!(
            4 * n < (2 * r + 1) * (2 * r + 1) && (r == 0 || (2 * r - 1) * (2 * r - 1) < 4 * n)
        ),
    }
}

/// Dec32<2> square root on 16-bit raw values: same statement in decimal.
#[kani::proof]
#[kani::unwind(34)]
fn dec2_sqrt_correctly_rounded() {
    let raw = kani::any::<i16>() as i32;
    let mode = any_mode();
    let got = Dec32::<2>::from_raw(raw).checked_sqrt(mode);
    if raw < 0 {
        assert!(got.is_none());
        return;
    }
    let r = got.unwrap().raw() as i64;
    let n = raw as i64 * 100;
    assert!(r >= 0);
    match mode {
        Rounding::Floor | Rounding::Trunc => assert!(r * r <= n && n < (r + 1) * (r + 1)),
        Rounding::Ceil => assert!(n <= r * r && (r == 0 || (r - 1) * (r - 1) < n)),
        _ => assert!(
            4 * n < (2 * r + 1) * (2 * r + 1) && (r == 0 || (2 * r - 1) * (2 * r - 1) < 4 * n)
        ),
    }
}

/// The square root never panics and never returns a negative value, for
/// every i32 raw value, in the two widest formats.
#[kani::proof]
#[kani::unwind(34)]
fn sqrt_total() {
    let raw: i32 = kani::any();
    let mode = any_mode();
    match Fx32::<30>::from_raw(raw).checked_sqrt(mode) {
        Some(r) => assert!(raw >= 0 && r.raw() >= 0),
        None => assert!(raw < 0),
    }
    match Dec32::<9>::from_raw(raw).checked_sqrt(mode) {
        Some(r) => assert!(raw >= 0 && r.raw() >= 0),
        None => assert!(raw < 0),
    }
}

/// The interpolation kernel on 8-bit ends and weights with a denominator up
/// to 8: the result is the exact value `y0 + (y1 - y0) * num / den` rounded
/// per the definition of each mode, and lies between the ends.
#[kani::proof]
fn interp_round_spec_8() {
    let (y0, y1) = (kani::any::<i8>() as i32, kani::any::<i8>() as i32);
    let den = kani::any::<u8>() as u32;
    let num = kani::any::<u8>() as u32;
    kani::assume(0 < den && den <= 8 && num <= den);
    let mode = any_mode();
    let r = interp_round(y0, y1, num, den, mode) as i64;
    let (lo, hi) = if y0 <= y1 { (y0, y1) } else { (y1, y0) };
    assert!(lo as i64 <= r && r <= hi as i64);
    // Exact value n / d, compared with r by cross-multiplication.
    let d = den as i64;
    let n = y0 as i64 * d + (y1 as i64 - y0 as i64) * num as i64;
    match mode {
        Rounding::Floor => assert!(r * d <= n && n < (r + 1) * d),
        Rounding::Ceil => assert!((r - 1) * d < n && n <= r * d),
        Rounding::Trunc => {
            if n >= 0 {
                assert!(r * d <= n && n < (r + 1) * d);
            } else {
                assert!((r - 1) * d < n && n <= r * d);
            }
        }
        Rounding::NearestTiesAway | Rounding::NearestTiesEven | Rounding::NearestTiesUp => {
            let twice = 2 * (n - r * d);
            assert!(-d <= twice && twice <= d);
            if twice == d {
                // The value is r + 1/2 and r was kept: the tie went down.
                match mode {
                    Rounding::NearestTiesAway => assert!(n < 0),
                    Rounding::NearestTiesEven => assert!(r % 2 == 0),
                    _ => assert!(false),
                }
            }
            if twice == -d {
                // The value is r - 1/2: the tie went up.
                match mode {
                    Rounding::NearestTiesAway => assert!(n > 0),
                    Rounding::NearestTiesEven => assert!(r % 2 == 0),
                    _ => {}
                }
            }
        }
    }
}

/// Interpolation with a weight never panics and stays between its ends, for
/// every pair of i32 ends and every i32 weight: `None` exactly outside
/// `[0, 1]`. Fx32<16> with a Fx32<8> weight, Dec32<2> with a Dec32<2> weight.
#[kani::proof]
fn lerp_total() {
    let (a, b, t): (i32, i32, i32) = (kani::any(), kani::any(), kani::any());
    let mode = any_mode();
    let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
    let fx = Fx32::<16>::from_raw(a).checked_lerp(Fx32::from_raw(b), Fx32::<8>::from_raw(t), mode);
    match fx {
        Some(r) => assert!(0 <= t && t <= 256 && lo <= r.raw() && r.raw() <= hi),
        None => assert!(t < 0 || t > 256),
    }
    let dec =
        Dec32::<2>::from_raw(a).checked_lerp(Dec32::from_raw(b), Dec32::<2>::from_raw(t), mode);
    match dec {
        Some(r) => assert!(0 <= t && t <= 100 && lo <= r.raw() && r.raw() <= hi),
        None => assert!(t < 0 || t > 100),
    }
}

/// Table lookup never panics and never reads out of bounds, for every table
/// of up to four entries with arbitrary 8-bit contents (sorted or not,
/// lengths equal or not) and every 8-bit abscissa; a result is the value of
/// an entry at that abscissa, or lies between the values of two adjacent
/// entries whose points bracket it. The search and the bounds do not depend on
/// the width of the values; 8 bits keep the division within the solver's
/// reach.
#[kani::proof]
#[kani::unwind(6)]
fn interp_total() {
    let xs: [i8; 4] = kani::any();
    let ys: [i8; 4] = kani::any();
    let (nx, ny): (usize, usize) = (kani::any(), kani::any());
    kani::assume(nx <= 4 && ny <= 4);
    let x = kani::any::<i8>() as i32;
    let fx = xs.map(|v| Fx32::<8>::from_raw(v as i32));
    let fy = ys.map(|v| Fx32::<16>::from_raw(v as i32));
    let got = Fx32::<8>::from_raw(x).checked_interp(&fx[..nx], &fy[..ny], any_mode());
    if nx == 0 || nx != ny {
        assert!(got.is_none());
    }
    if let Some(r) = got {
        let r = r.raw();
        // Some entry holds x exactly and gives its value, or two adjacent
        // entries bracket x and the result lies between their values.
        let mut inside = false;
        let mut i = 0;
        while i < ny {
            if xs[i] as i32 == x && r == ys[i] as i32 {
                inside = true;
            }
            if i + 1 < ny {
                let (p, q) = (ys[i] as i32, ys[i + 1] as i32);
                let brackets = xs[i] as i32 <= x && x <= xs[i + 1] as i32;
                if brackets && ((p <= r && r <= q) || (q <= r && r <= p)) {
                    inside = true;
                }
            }
            i += 1;
        }
        assert!(inside);
    }
}

/// The reciprocal never panics, for every i32 raw value: in Fx32<24> and
/// Dec32<2> it is `None` exactly for zero or a result out of range (in
/// Dec32<2> every non-zero value has a reciprocal that fits), and a result
/// has the sign of its input or is zero. The same holds without the range
/// statement at the largest scales, Fx32<30> and Dec32<9>, where the
/// numerator is 2^60 and 10^18. The value is the subject of `recip_value`.
#[kani::proof]
fn recip_total() {
    let raw: i32 = kani::any();
    let mode = any_mode();
    let fx = Fx32::<24>::from_raw(raw).checked_recip(mode);
    let dec = Dec32::<2>::from_raw(raw).checked_recip(mode);
    // 2^48 / raw fits exactly when raw is outside (-2^17, 2^17].
    assert!(fx.is_none() == (raw > -(1 << 17) && raw <= (1 << 17)));
    assert!(dec.is_some() == (raw != 0));
    if let Some(r) = fx {
        assert!(r.raw() == 0 || (r.raw() < 0) == (raw < 0));
    }
    if let Some(r) = dec {
        assert!(r.raw() == 0 || (r.raw() < 0) == (raw < 0));
    }
    let wide = Fx32::<30>::from_raw(raw).checked_recip(mode);
    let wide_dec = Dec32::<9>::from_raw(raw).checked_recip(mode);
    if raw == 0 {
        assert!(wide.is_none() && wide_dec.is_none());
    }
}

/// The hypotenuse of two 8-bit raw values is correctly rounded in every
/// mode (checked by squaring), and identical in the two types.
#[kani::proof]
#[kani::unwind(34)]
fn hypot_correctly_rounded_8() {
    let (a, b) = (kani::any::<i8>() as i32, kani::any::<i8>() as i32);
    let mode = any_mode();
    let r = Fx32::<16>::from_raw(a)
        .checked_hypot(Fx32::from_raw(b), mode)
        .unwrap()
        .raw() as i64;
    let d = Dec32::<2>::from_raw(a)
        .checked_hypot(Dec32::from_raw(b), mode)
        .unwrap()
        .raw() as i64;
    assert!(r == d && r >= 0);
    let n = (a as i64) * (a as i64) + (b as i64) * (b as i64);
    match mode {
        Rounding::Floor | Rounding::Trunc => assert!(r * r <= n && n < (r + 1) * (r + 1)),
        Rounding::Ceil => assert!(n <= r * r && (r == 0 || (r - 1) * (r - 1) < n)),
        _ => assert!(
            4 * n < (2 * r + 1) * (2 * r + 1) && (r == 0 || (2 * r - 1) * (2 * r - 1) < 4 * n)
        ),
    }
}

/// The hypotenuse never panics at the top of the range: one leg is
/// `k * 2^16` for every 16-bit `k` (so it reaches `i32::MIN`), the other is
/// one of the extremes and small values, in both types. The sum of squares
/// cannot overflow; a result is not below the first leg; the most negative
/// value never has a result. A fully free 32-bit leg is beyond the solver
/// (its square feeds the 32 steps of the root); the tests cover it.
#[kani::proof]
#[kani::unwind(34)]
fn hypot_total() {
    let a = (kani::any::<i16>() as i32) << 16;
    let b = match kani::any::<u8>() % 6 {
        0 => 0,
        1 => 1,
        2 => -1,
        3 => i32::MAX,
        4 => i32::MIN,
        _ => 65_536,
    };
    let mode = any_mode();
    let fx = Fx32::<16>::from_raw(a).checked_hypot(Fx32::from_raw(b), mode);
    let dec = Dec32::<2>::from_raw(b).checked_hypot(Dec32::from_raw(a), mode);
    if a == i32::MIN || b == i32::MIN {
        assert!(fx.is_none() && dec.is_none());
    }
    if let Some(r) = fx {
        assert!(r.raw() as i64 >= (a as i64).abs());
    }
    if let Some(r) = dec {
        assert!(r.raw() as i64 >= (a as i64).abs());
    }
    if b == 0 && a != i32::MIN {
        assert!(fx.is_some() && dec.is_some());
    }
}

fn narrow(x: U128) -> u128 {
    ((x.hi as u128) << 64) | x.lo as u128
}

fn any_wide() -> (U128, u128) {
    let x = U128 {
        hi: kani::any(),
        lo: kani::any(),
    };
    (x, narrow(x))
}

/// The two-limb addition, subtraction, comparison and shifts agree with
/// native 128-bit arithmetic, for every pair of values and every shift
/// count (including counts of 128 and above, which give zero).
#[kani::proof]
fn wide_matches_u128() {
    let ((a, a128), (b, b128)) = (any_wide(), any_wide());
    assert!(narrow(a.add(b)) == a128.wrapping_add(b128));
    assert!(narrow(a.sub(b)) == a128.wrapping_sub(b128));
    assert!(a.lt(b) == (a128 < b128));
    let n: u32 = kani::any();
    let (r, l) = if n < 128 {
        (a128 >> n, a128 << n)
    } else {
        (0, 0)
    };
    assert!(narrow(a.shr(n)) == r);
    assert!(narrow(a.shl(n)) == l);
}

/// The rounded wide shift meets the definition of each mode, for every
/// 128-bit value and every shift count from 1 to 130: the result `q`
/// satisfies the mode's inequality between `q * 2^n` and the value.
#[kani::proof]
fn wide_shr_round_spec() {
    let (x, x128) = any_wide();
    let n: u32 = kani::any();
    kani::assume(n >= 1 && n <= 130);
    let mode = any_mode();
    let q = narrow(x.shr_round(n, mode));
    // floor and remainder, without overflow for n >= 128.
    let (floor, rem) = if n < 128 {
        (x128 >> n, x128 & ((1u128 << n) - 1))
    } else {
        (0, x128)
    };
    // Compare the remainder with half a step, 2^(n-1) (above every value
    // when n > 128).
    let (below_half, at_half) = if n <= 128 {
        let half = 1u128 << (n - 1);
        (rem < half, rem == half)
    } else {
        (true, false)
    };
    let want = match mode {
        Rounding::Floor | Rounding::Trunc => floor,
        Rounding::Ceil => floor + (rem != 0) as u128,
        Rounding::NearestTiesEven if at_half => floor + (floor & 1),
        _ if at_half => floor + 1,
        _ => floor + !below_half as u128,
    };
    assert!(q == want);
}

/// The exponentials at their exact points, for every integer argument of
/// the working formats and every mode: no panic; `2^n` is the exact power
/// when it is representable, `None` above the range and zero or one step
/// far below it; `10^n` in decimal is the exact power when representable;
/// `e^0` is one. (The value for a fractional argument is established by
/// the tests.)
#[kani::proof]
#[kani::unwind(10)]
fn exp_exact_points() {
    let n = kani::any::<i8>() as i32;
    let mode = any_mode();
    // Fx32<24>: integers -128..=127, 2^n representable for -24 <= n <= 6.
    let fx = Fx32::<24>::from_raw(n << 24).checked_exp2(mode);
    if n >= 7 {
        assert!(fx.is_none());
    } else if n >= -24 {
        assert!(fx.unwrap().raw() == 1 << (n + 24));
    } else if n <= -26 {
        assert!(fx.unwrap().raw() == matches!(mode, Rounding::Ceil) as i32);
    }
    // Dec32<2>: 2^n * 100 is an integer for n >= -2 and fits for n <= 24.
    let dec = Dec32::<2>::from_raw(n * 100);
    let p2 = dec.checked_exp2(mode);
    if n >= 25 {
        assert!(p2.is_none());
    } else if n >= 0 {
        assert!(p2.unwrap().raw() == 100 << n);
    } else if n >= -2 {
        assert!(p2.unwrap().raw() == 100 >> -n);
    }
    // 10^n * 100 = 10^(n + 2): representable for -2 <= n <= 7.
    let p10 = dec.checked_exp10(mode);
    if n >= 8 {
        assert!(p10.is_none());
    } else if n >= -2 {
        let mut want = 1;
        let mut i = 0;
        while i < n + 2 {
            want *= 10;
            i += 1;
        }
        assert!(p10.unwrap().raw() == want);
    }
    if n == 0 {
        assert!(Fx32::<24>::from_raw(0).checked_exp(mode).unwrap().raw() == 1 << 24);
        assert!(dec.checked_exp(mode).unwrap().raw() == 100);
        assert!(Fx32::<24>::from_raw(0).checked_exp10(mode).unwrap().raw() == 1 << 24);
    }
}

/// The three exponentials never panic and never return a negative value,
/// for every raw argument of the working formats and every mode; zero
/// gives exactly one; the most negative argument gives zero, or one step
/// under `Ceil`; the largest gives `None`. This covers every overflow,
/// shift and index of the kernel, the reduction and the final rounding;
/// the value of the result is not proved. The slowest harness: about ten
/// minutes.
#[kani::proof]
#[kani::unwind(10)]
fn exp_total() {
    let raw: i32 = kani::any();
    let mode = any_mode();
    let fx = Fx32::<24>::from_raw(raw);
    let dec = Dec32::<2>::from_raw(raw);
    let results = [
        fx.checked_exp(mode).map(|r| r.raw()),
        fx.checked_exp2(mode).map(|r| r.raw()),
        fx.checked_exp10(mode).map(|r| r.raw()),
        dec.checked_exp(mode).map(|r| r.raw()),
        dec.checked_exp2(mode).map(|r| r.raw()),
        dec.checked_exp10(mode).map(|r| r.raw()),
    ];
    let mut i = 0;
    while i < 6 {
        let one = if i < 3 { 1 << 24 } else { 100 };
        // What the model of the exponentials allows.
        assert!(allows::exp(raw, one, mode, results[i]));
        match results[i] {
            Some(r) => {
                assert!(r >= 0);
                assert!(raw != i32::MAX);
                if raw == 0 {
                    assert!(r == one);
                }
                if raw == i32::MIN {
                    assert!(r == matches!(mode, Rounding::Ceil) as i32);
                }
            }
            None => assert!(raw > 0),
        }
        i += 1;
    }
}

/// The logarithms at their exact points: `log2` of every power of two of
/// `Fx32<16>` and of `Dec32<2>`, `log10` of every power of ten, `ln 1`,
/// for every mode. (The value elsewhere is established by the tests.)
#[kani::proof]
#[kani::unwind(12)]
fn log_exact_points() {
    let mode = any_mode();
    let e: u32 = kani::any();
    kani::assume(e <= 30);
    // Fx32<16>: 2^e / 2^16 = 2^(e - 16), and e - 16 is always a value.
    let got = Fx32::<16>::from_raw(1 << e).checked_log2(mode);
    assert!(got.unwrap().raw() == (e as i32 - 16) << 16);
    // Dec32<2>: 100 * 2^e fits for e <= 24; 2^-1 = 0.50 and 2^-2 = 0.25.
    if e <= 24 {
        let got = Dec32::<2>::from_raw(100 << e).checked_log2(mode);
        assert!(got.unwrap().raw() == e as i32 * 100);
    }
    assert!(Dec32::<2>::from_raw(50).checked_log2(mode).unwrap().raw() == -100);
    assert!(Dec32::<2>::from_raw(25).checked_log2(mode).unwrap().raw() == -200);
    // 10^k / 100 = 10^(k - 2).
    let k: u32 = kani::any();
    kani::assume(k <= 9);
    let mut p = 1i32;
    let mut i = 0;
    while i < k {
        p *= 10;
        i += 1;
    }
    let got = Dec32::<2>::from_raw(p).checked_log10(mode);
    assert!(got.unwrap().raw() == (k as i32 - 2) * 100);
    if k <= 4 {
        let got = Fx32::<16>::from_raw(p << 16).checked_log10(mode);
        assert!(got.unwrap().raw() == (k as i32) << 16);
    }
    assert!(Fx32::<16>::ONE.checked_ln(mode).unwrap().raw() == 0);
    assert!(Dec32::<2>::from_raw(100).checked_ln(mode).unwrap().raw() == 0);
}

/// Zero and the negative values have no logarithm, in any format and mode.
#[kani::proof]
#[kani::unwind(12)]
fn log_of_non_positive_is_none() {
    let raw: i32 = kani::any();
    kani::assume(raw <= 0);
    let mode = any_mode();
    let fx = Fx32::<30>::from_raw(raw);
    let dec = Dec32::<9>::from_raw(raw);
    assert!(fx.checked_ln(mode).is_none());
    assert!(fx.checked_log2(mode).is_none());
    assert!(fx.checked_log10(mode).is_none());
    assert!(dec.checked_ln(mode).is_none());
    assert!(dec.checked_log2(mode).is_none());
    assert!(dec.checked_log10(mode).is_none());
}

/// The kernel of the logarithms never panics, for every positive raw
/// value: no overflow in the reduction or in the polynomial, no index out
/// of the tables. Its result is below 31, in units of 2^-59. (Its value
/// is established by the tests.)
///
/// Kissat, not the default solver: the ten nested 64-bit products of the
/// polynomial make this the slowest harness, and with CaDiCaL its time
/// went from seven minutes to more than an hour on the same code.
#[kani::proof]
#[kani::unwind(12)]
#[kani::solver(kissat)]
fn log_kernel_total() {
    let a: u32 = kani::any();
    kani::assume(a >= 1 && a <= i32::MAX as u32);
    assert!(log2_int(a) < 31 << 59);
}

/// The short kernel of the logarithms never panics, for every positive raw
/// value: no overflow or underflow in the reduction or in the polynomial,
/// no index out of the tables. Its result is below 31, in units of 2^-38.
/// (Its value is established by the tests.)
#[kani::proof]
#[kani::unwind(7)]
#[kani::solver(kissat)]
fn log_short_kernel_total() {
    let a: u32 = kani::any();
    kani::assume(a >= 1 && a <= i32::MAX as u32);
    assert!(log2_short(a) < 31 << 38);
}

/// The scaling and the rounding of the logarithms never panic, for every
/// kernel result below 31, every offset below 31, every normalised
/// constant, every shift the formats use (33 to 65, and 12 to 44 with the
/// short kernel, whose units are 21 bits coarser) and every mode. With
/// `log_kernel_total` and `log_short_kernel_total` this covers the six
/// functions in every format.
#[kani::proof]
fn log_round_total() {
    let log: u64 = kani::any();
    let off: u64 = kani::any();
    let mant: u64 = kani::any();
    let shift: u32 = kani::any();
    kani::assume(log < 31 << 59 && off < 31 << 59);
    kani::assume(mant >= 1 << 63);
    kani::assume(shift >= 12 && shift <= 65);
    let _ = log_round(log, off, mant, shift, any_mode());
}

/// The wide logarithm behind the powers never panics, for every magnitude
/// of a raw value: no overflow in the two reductions, no index out of the
/// tables. Its result is at most 31, in units of 2^-120. (Its value is
/// established by the tests.)
///
/// Kissat, as for `log_kernel_total`: the same nested products.
#[kani::proof]
#[kani::unwind(10)]
#[kani::solver(kissat)]
fn pow_log_total() {
    let a: u32 = kani::any();
    kani::assume(a >= 1 && a <= 1 << 31);
    let log = log2_wide(a);
    assert!(log.hi <= 31 << 56);
}

/// The exact integer power agrees with repeated multiplication, for every
/// 8-bit base, alone or times 2^12, and every exponent up to 5: the value
/// when it fits, `None` when a product overflows.
#[kani::proof]
#[kani::unwind(7)]
fn pow_u64_small_exponents() {
    let base = (kani::any::<u8>() as u64) << if kani::any() { 12 } else { 0 };
    let e: u32 = kani::any();
    kani::assume(e >= 1 && e <= 5);
    let mut want = Some(1u64);
    let mut i = 0;
    while i < e {
        want = match want {
            Some(w) => w.checked_mul(base),
            None => None,
        };
        i += 1;
    }
    assert!(pow_u64(base, e) == want);
}

/// The exponent of the approximate path never panics, for every 128-bit
/// logarithm and every 64-bit multiplier, of either sign: the integer part
/// is within -257..=256.
#[kani::proof]
fn pow_exponent_total() {
    let d = U128 {
        hi: kani::any(),
        lo: kani::any(),
    };
    let (k, _) = exponent(d, kani::any(), kani::any());
    assert!(k >= -257 && k <= 256);
}

/// The rounding of the approximate path never panics, for every exponent
/// the harness above can produce, every fraction and every mode, at the
/// largest scales.
#[kani::proof]
fn pow_round_total() {
    let k: i64 = kani::any();
    kani::assume(k >= -257 && k <= 256);
    let scale = if kani::any() { 1 << 30 } else { 1_000_000_000 };
    let _ = exp2_magnitude(k, kani::any(), scale, false, any_mode());
}

/// The fixed powers, for every mode: `x^0` is one for every raw value;
/// zero to a positive power is zero and to a negative one `None`, for
/// every exponent.
#[kani::proof]
#[kani::unwind(34)]
fn powi_trivial() {
    let raw: i32 = kani::any();
    let mode = any_mode();
    let fx = Fx32::<16>::from_raw(raw);
    let dec = Dec32::<2>::from_raw(raw);
    assert!(fx.checked_powi(0, mode).unwrap().raw() == 1 << 16);
    assert!(dec.checked_powi(0, mode).unwrap().raw() == 100);
    let n: i32 = kani::any();
    kani::assume(n != 0);
    let zero = Dec32::<2>::from_raw(0).checked_powi(n, mode);
    if n > 0 {
        assert!(zero.unwrap().raw() == 0);
    } else {
        assert!(zero.is_none());
    }
}

/// Small powers never panic and have the sign of the exact result, for
/// every 8-bit raw value, every exponent from -8 to 8 and every mode, in
/// one binary and one decimal format; `x^1` is `x`.
#[kani::proof]
#[kani::unwind(34)]
fn powi_small_total() {
    let raw = kani::any::<i8>() as i32;
    let n = kani::any::<i8>() as i32;
    kani::assume(n >= -8 && n <= 8);
    let mode = any_mode();
    let negative = raw < 0 && n % 2 != 0;
    let fx = Fx32::<4>::from_raw(raw).checked_powi(n, mode);
    let dec = Dec32::<1>::from_raw(raw).checked_powi(n, mode);
    if let Some(r) = fx {
        assert!(if negative { r.raw() <= 0 } else { r.raw() >= 0 });
    }
    if let Some(r) = dec {
        assert!(if negative { r.raw() <= 0 } else { r.raw() >= 0 });
    }
    if n == 1 {
        assert!(fx.unwrap().raw() == raw && dec.unwrap().raw() == raw);
    }
    if raw == 0 && n < 0 {
        assert!(fx.is_none() && dec.is_none());
    }
}

/// The exact root is a root, and `None` only when there is none, for every
/// 8-bit radicand and the indices 2 to 6, each as a constant: a square
/// root, a search, two square roots, and a square root then a search. (With
/// a symbolic index the solver ran out of memory.) The 64-bit powers call
/// the same function.
#[kani::proof]
#[kani::unwind(17)]
fn pow_root_small() {
    let p = kani::any::<u8>() as u64;
    kani::assume(p >= 1);
    // No integer above 15 is a root: 16^2 is above every radicand.
    let t = (kani::any::<u8>() & 15) as u64;
    match root(p, 2) {
        Some(s) => assert!(s * s == p),
        None => assert!(t * t != p),
    }
    match root(p, 3) {
        Some(s) => assert!(s * s * s == p),
        None => assert!(t * t * t != p),
    }
    match root(p, 4) {
        Some(s) => assert!(s * s * s * s == p),
        None => assert!(t * t * t * t != p),
    }
    match root(p, 5) {
        Some(s) => assert!(s.pow(5) == p),
        None => assert!(t.pow(5) != p),
    }
    match root(p, 6) {
        Some(s) => assert!(s.pow(6) == p),
        None => assert!(t.pow(6) != p),
    }
}

/// The exact root never panics and is below 2^32, for every radicand and
/// the index two: the trailing zeros, the test of the residue and the
/// square root, on the whole width.
#[kani::proof]
#[kani::unwind(34)]
fn pow_root_square_total() {
    let p: u64 = kani::any();
    if let Some(s) = root(p, 2) {
        assert!(s >> 32 == 0);
    }
}

/// From the index 64 up, only zero and one have a root, for every
/// radicand and every such index.
#[kani::proof]
#[kani::unwind(2)]
fn pow_root_large_index() {
    let p: u64 = kani::any();
    let b: u64 = kani::any();
    kani::assume(b >= 64);
    assert!(root(p, b) == if p <= 1 { Some(p) } else { None });
}

/// The test that precedes the square roots refuses no power: the square,
/// the fourth and the eighth power of every odd 8-bit integer pass it, and
/// it is the comparison of the low bits with one.
#[kani::proof]
fn pow_even_power_residue() {
    let s = (kani::any::<u8>() | 1) as u64;
    let (s2, s4) = (s * s, s * s * s * s);
    assert!(is_even_power_residue(s2, 1));
    assert!(is_even_power_residue(s4, 2));
    assert!(is_even_power_residue(s4 * s4, 3));
    let n: u64 = kani::any();
    let v: u32 = kani::any();
    kani::assume(v >= 1 && v <= 5);
    assert!(is_even_power_residue(n, v) == (n % (4 << v) == 1));
}

/// The root of a denominator, read from its exponents: for every pair of
/// exponents a 64-bit format can leave and every index, no panic; a root is
/// returned exactly when the index divides both, and it is then
/// `2^(twos / b) * 5^(fives / b)`.
#[kani::proof]
#[kani::unwind(8)]
fn pow_scale_root() {
    let (twos, fives): (u32, u32) = (kani::any(), kani::any());
    let b: u64 = kani::any();
    kani::assume(twos <= 62 && fives <= 18 && b >= 2);
    let got = scale_root(twos, fives, b);
    let divides = twos as u64 % b == 0 && fives as u64 % b == 0;
    assert!(got.is_some() == divides);
    if let Some(t) = got {
        let (i, j) = ((twos as u64 / b) as u32, (fives as u64 / b) as u32);
        assert!(t == 5u64.pow(j) << i);
    }
}

/// The reduction of a value against its scale without a division, in
/// `Fx32<16>` for every 64-bit value, and in `Dec32<2>` for an 8-bit value
/// at the bottom or at the top of the word: the numerator times the scale
/// is the value times the denominator, the denominator divides the scale,
/// and the two have no common factor left. (A symbolic division by five of
/// a whole word did not finish.)
#[kani::proof]
#[kani::unwind(4)]
fn pow_reduced() {
    let v: u64 = kani::any();
    let (num, den) = pow_reduced_terms(v, fx_scale(16));
    assert!(den.is_power_of_two() && den <= 1 << 16);
    assert!((num as u128) << 16 == v as u128 * den as u128);
    assert!(den == 1 || num & 1 == 1);
    let Some(scale) = dec_scale(2) else {
        return;
    };
    let v = (kani::any::<u8>() as u64) << if kani::any() { 56 } else { 0 };
    let (num, den) = pow_reduced_terms(v, scale);
    assert!(den != 0 && 100 % den == 0);
    assert!(num as u128 * 100 == v as u128 * den as u128);
    assert!(den % 2 != 0 || num & 1 == 1);
    assert!(den % 5 != 0 || num % 5 != 0);
}

/// The reduction of a base against its scale, in `Fx32<16>` for every raw
/// value but zero, and in `Dec32<2>` for an 8-bit value at the bottom or
/// at the top of the word: the numerator times the scale is the value
/// times the denominator, and the two have no common factor left. (A
/// symbolic division by five of a whole word did not finish.)
#[kani::proof]
#[kani::unwind(4)]
fn pow_lowest() {
    let a: u32 = kani::any();
    kani::assume(a != 0);
    let (num, twos, fives) = pow_lowest_terms(a, fx_scale(16));
    assert!(fives == 0 && twos <= 16);
    assert!((num as u64) << 16 == (a as u64) << twos);
    assert!(twos == 0 || num & 1 == 1);
    let Some(scale) = dec_scale(2) else {
        return;
    };
    let a = (kani::any::<u8>() as u32) << if kani::any() { 24 } else { 0 };
    kani::assume(a != 0);
    let (num, twos, fives) = pow_lowest_terms(a, scale);
    assert!(twos <= 2 && fives <= 2);
    let den = (1u64 << twos)
        * if fives == 0 {
            1
        } else if fives == 1 {
            5
        } else {
            25
        };
    assert!(num as u64 * 100 == a as u64 * den);
    assert!(twos == 0 || num & 1 == 1);
    assert!(fives == 0 || num % 5 != 0);
}

/// The scaling of the logarithm by the inverse of the scale never panics:
/// the shifted 128-bit product, for every pair and every shift.
#[kani::proof]
fn wide_mul_shr_total() {
    let a = U128 {
        hi: kani::any(),
        lo: kani::any(),
    };
    let b = U128 {
        hi: kani::any(),
        lo: kani::any(),
    };
    let n: u32 = kani::any();
    kani::assume(n >= 1 && n <= 127);
    let _ = a.mul_shr(b, n);
}

/// Zero to a power of the same format, for every exponent and every
/// mode: zero for a positive exponent, `None` for a negative one, one for
/// zero. (A symbolic base makes the solver follow the whole approximate
/// path: the other fixed cases are left to the tests.)
#[kani::proof]
fn pow_of_zero() {
    let exp: i32 = kani::any();
    let zero = Fx32::<16>::ZERO.checked_pow(Fx32::from_raw(exp), any_mode());
    if exp > 0 {
        assert!(zero.unwrap().raw() == 0);
    } else if exp < 0 {
        assert!(zero.is_none());
    } else {
        assert!(zero.unwrap().raw() == 1 << 16);
    }
}

/// The same in decimal, for 8-bit exponents: the reduction of the exponent
/// against a decimal scale.
#[kani::proof]
#[kani::unwind(4)]
fn pow_of_zero_dec() {
    let exp = kani::any::<i8>() as i32;
    let zero = Dec32::<2>::ZERO.checked_pow(Dec32::from_raw(exp), any_mode());
    if exp > 0 {
        assert!(zero.unwrap().raw() == 0);
    } else if exp < 0 {
        assert!(zero.is_none());
    } else {
        assert!(zero.unwrap().raw() == 100);
    }
}

fn any_linear<const D: u32>() -> Linear<D> {
    let (factor, offset): (i32, i32) = (kani::any(), kani::any());
    kani::assume(factor != 0);
    match Linear::new(Dec32::from_raw(factor), Dec32::from_raw(offset)) {
        Some(coding) => coding,
        None => unreachable!(),
    }
}

/// Decoding a signal, every 64-bit raw integer with every coding: no
/// panic. With a 32-bit raw integer and a 16-bit factor: `Some` exactly
/// when `raw * factor + offset` fits, and then that value.
#[kani::proof]
fn signal_decode_exact() {
    let _ = any_linear::<2>().checked_decode(kani::any());
    let (raw, factor, offset): (i32, i16, i32) = (kani::any(), kani::any(), kani::any());
    if let Some(coding) = Linear::<2>::new(Dec32::from_raw(factor as i32), Dec32::from_raw(offset))
    {
        let exact = (raw as i64) * (factor as i64) + offset as i64;
        match coding.checked_decode(raw as i64) {
            Some(v) => assert!(v.raw() as i64 == exact),
            None => assert!(exact > i32::MAX as i64 || exact < i32::MIN as i64),
        }
    } else {
        assert!(factor == 0);
    }
}

/// Encoding a signal, every value with every coding: no panic, and a
/// quotient below 2^32 in magnitude. Its value is the subject of
/// `signal_encode_value`.
#[kani::proof]
fn signal_encode_total() {
    let raw = any_linear::<2>().encode(Dec32::from_raw(kani::any()), any_mode());
    assert!(-(1i64 << 32) < raw && raw < (1i64 << 32));
}

/// Encoding, every i32 value, every coding of Dec32<2> and every mode: one
/// call of `div_round_pos`, on `value - offset`, exact in an i64, and the
/// factor, both with the opposite sign when the factor is negative (the same
/// quotient, with a positive divisor); the result is its quotient. With
/// `div_round_rounding` this is the exact quotient rounded per mode.
#[kani::proof]
#[kani::stub(div_round_pos, div_round_pos_model)]
fn signal_encode_value() {
    let coding = any_linear::<2>();
    let value: i32 = kani::any();
    let mode = any_mode();
    let got = coding.encode(Dec32::from_raw(value), mode);
    let (n, d, v) = div_call(0, mode);
    let num = value as i64 - coding.offset().raw() as i64;
    let factor = coding.factor().raw() as i64;
    if factor > 0 {
        assert!(n == num && d == factor);
    } else {
        assert!(n == -num && d == -factor);
    }
    assert!(got == v);
}

/// Encoding is the rounded division of `value - offset` by the factor,
/// for either sign of the factor: every 8-bit value, factor and offset.
#[kani::proof]
fn signal_encode_8() {
    let (value, factor, offset): (i8, i8, i8) = (kani::any(), kani::any(), kani::any());
    let mode = any_mode();
    let coding = Linear::<1>::new(
        Dec32::from_raw(factor as i32),
        Dec32::from_raw(offset as i32),
    );
    if let Some(coding) = coding {
        let want = div_round(value as i64 - offset as i64, factor as i64, mode);
        assert!(Some(coding.encode(Dec32::from_raw(value as i32), mode)) == want);
    }
}

/// Encoding a decoded value gives the raw integer back, in every mode:
/// every 8-bit raw integer, non-zero factor and offset.
#[kani::proof]
fn signal_round_trip_8() {
    let (raw, factor, offset): (i8, i8, i8) = (kani::any(), kani::any(), kani::any());
    kani::assume(factor != 0);
    let coding = Linear::<1>::new(
        Dec32::from_raw(factor as i32),
        Dec32::from_raw(offset as i32),
    );
    if let Some(coding) = coding {
        match coding.checked_decode(raw as i64) {
            Some(v) => assert!(coding.encode(v, any_mode()) == raw as i64),
            None => unreachable!(),
        }
    }
}

/// A signal with any range and any reserved codes, every raw integer and
/// every value. The answer of `decode` is the one of the specification,
/// case by case: the codes first, then the range, then the exact value or
/// `OutOfRange` when it does not fit.
#[kani::proof]
fn signal_def_total() {
    let def = SignalDef {
        coding: any_linear::<2>(),
        raw_min: kani::any(),
        raw_max: kani::any(),
        not_available: kani::any(),
        error: kani::any(),
    };
    let raw: i64 = kani::any();
    let in_range = def.raw_min <= raw && raw <= def.raw_max;
    let value = def.coding.checked_decode(raw);
    match def.decode(raw) {
        Signal::NotAvailable => assert!(def.not_available == Some(raw)),
        Signal::Error => assert!(def.error == Some(raw) && def.not_available != Some(raw)),
        Signal::Valid(v) => {
            assert!(def.not_available != Some(raw) && def.error != Some(raw));
            assert!(in_range && value == Some(v));
        }
        Signal::OutOfRange => {
            assert!(def.not_available != Some(raw) && def.error != Some(raw));
            assert!(!in_range || value.is_none());
        }
    }
}

/// A value is encoded exactly when the rounded raw integer reads back as a
/// value: any range and any reserved codes, every 8-bit value, factor and
/// offset. (With 32-bit operands the division did not finish.)
#[kani::proof]
fn signal_def_encode_8() {
    let (value, factor, offset): (i8, i8, i8) = (kani::any(), kani::any(), kani::any());
    let coding = Linear::<1>::new(
        Dec32::from_raw(factor as i32),
        Dec32::from_raw(offset as i32),
    );
    if let Some(coding) = coding {
        let def = SignalDef {
            coding,
            raw_min: kani::any(),
            raw_max: kani::any(),
            not_available: kani::any(),
            error: kani::any(),
        };
        let (x, mode) = (Dec32::from_raw(value as i32), any_mode());
        let sent = def.coding.encode(x, mode);
        match def.checked_encode(x, mode) {
            Some(q) => assert!(q == sent && def.decode(q).is_valid()),
            None => assert!(!def.decode(sent).is_valid()),
        }
    }
}

/// The polynomials of the sine and the cosine never underflow, for every
/// squared argument up to one quarter: each partial sum stays within its
/// leading coefficient.
#[kani::proof]
#[kani::unwind(12)]
fn trig_poly_total() {
    let z: u64 = kani::any();
    kani::assume(z <= 1 << 62);
    assert!(poly(&COS_POLY, z) <= 0x4ef4f326f9177969);
    assert!(poly(&SIN_POLY, z) <= 0x1a51a6625307d323);
}

/// The reduction never panics, for every 64-bit argument and every 128-bit
/// constant: the rest is at most one half.
#[kani::proof]
fn trig_reduce_total() {
    let c = U128 {
        hi: kani::any(),
        lo: kani::any(),
    };
    let (q, _, g) = reduce(kani::any(), c);
    assert!(q <= 1 << 32);
    assert!(g.hi <= 1 << 63);
    assert!(g.hi < 1 << 63 || g.lo == 0);
}

/// The kernel never panics, at the largest scales, for the sine and the
/// cosine, for the reduced arguments of 8 significant bits at the top of
/// the range (up to one half) and at its bottom: the interval is ordered
/// and stays within the scale. The other arguments are tested only: 64
/// symbolic bits through fifteen products are beyond the solver.
#[kani::proof]
#[kani::unwind(12)]
fn trig_magnitude_total() {
    let k: u8 = kani::any();
    kani::assume(k != 0);
    let g = if kani::any() {
        U128 {
            hi: (k as u64) << 56,
            lo: 0,
        }
    } else {
        U128 {
            hi: 0,
            lo: k as u64,
        }
    };
    kani::assume(g.hi <= 1 << 63);
    let scale: u32 = if kani::any() { 1 << 30 } else { 1_000_000_000 };
    let (low, mid, high) = magnitude(g, scale, kani::any(), None);
    let top = U128 {
        hi: scale as u64 >> 2,
        lo: (scale as u64) << 62,
    };
    assert!(!mid.lt(low) && !high.lt(mid));
    assert!(!top.lt(high));
}

/// The three-product high half never panics and is the high half of the
/// product, less at most two: for every pair of words made of two 8-bit
/// values, one at the bottom and one at the top of each 32-bit half (the
/// carries between the halves), and for the largest words.
#[kani::proof]
fn trig_high3_total() {
    let word = || {
        let (lo, hi): (u8, u8) = (kani::any(), kani::any());
        if kani::any() {
            ((hi as u64) << 56) | lo as u64
        } else {
            ((hi as u64) << 24) | ((lo as u64) << 32)
        }
    };
    let (a, b) = (word(), word());
    let got = high3(a, b);
    let want = U128::mul(a, b).hi;
    assert!(got <= want && want - got <= 2);
    assert!(high3(u64::MAX, u64::MAX) == u64::MAX - 2);
}

/// The short polynomials never underflow, for every squared argument of
/// 32 bits (the kernel passes at most 2^30): each partial sum stays
/// within its leading coefficient.
#[kani::proof]
#[kani::unwind(8)]
fn trig_poly_short_total() {
    let z: u32 = kani::any();
    assert!(poly_short(&COS_POLY, 6, z as u64) <= 0x4ef4f326f9177969);
    assert!(poly_short(&SIN_POLY, 5, z as u64) <= 0x1a51a6625307d323);
}

/// The short kernel never panics, at the scales `2^16`, `10^4` and one,
/// for the sine and the cosine, with and without the exact leading term,
/// for the reduced arguments of 8 significant bits at the top of the
/// range (up to one half) and at its bottom: the interval is ordered and
/// stays within the scale, and within an exact leading term.
#[kani::proof]
#[kani::unwind(8)]
fn trig_magnitude_short_total() {
    let k: u8 = kani::any();
    kani::assume(k != 0);
    let g = if kani::any() {
        U128 {
            hi: (k as u64) << 56,
            lo: 0,
        }
    } else {
        U128 {
            hi: 0,
            lo: k as u64,
        }
    };
    kani::assume(g.hi <= 1 << 63);
    let scale: u32 = if kani::any() {
        SHORT_SCALE
    } else if kani::any() {
        10_000
    } else {
        1
    };
    let cosine: bool = kani::any();
    let exact: Option<u32> = if kani::any() { Some(kani::any()) } else { None };
    let (low, mid, high) = magnitude_short(g, scale, cosine, exact);
    assert!(!mid.lt(low) && !high.lt(mid));
    let top = match exact {
        Some(a) if !cosine => U128 {
            hi: a as u64 >> 2,
            lo: (a as u64) << 62,
        },
        _ => U128 {
            hi: scale as u64 >> 2,
            lo: (scale as u64) << 62,
        },
    };
    assert!(!top.lt(high));
}

/// At zero the sine is zero and the cosine one, in every format and every
/// mode.
#[kani::proof]
fn trig_zero() {
    let f: u32 = kani::any();
    kani::assume(f <= 30);
    let d: usize = kani::any();
    kani::assume(d <= 9);
    let mode = any_mode();
    assert!(fx_sin_cos(0, f, false, mode) == 0);
    assert!(fx_sin_cos(0, f, true, mode) == 1 << f);
    assert!(dec_sin_cos(0, d, false, mode) == 0);
    let ones = [
        1,
        10,
        100,
        1_000,
        10_000,
        100_000,
        1_000_000,
        10_000_000,
        100_000_000,
        1_000_000_000,
    ];
    assert!(Some(&dec_sin_cos(0, d, true, mode)) == ones.get(d));
    assert!(Dec32::<2>::ZERO.cos(mode).raw() == 100);
    assert!(Fx32::<24>::ZERO.cos(mode).raw() == 1 << 24);
}

/// The sine and the cosine never panic and stay within one, for every
/// 8-bit raw argument at the scale one, in binary and in decimal.
#[kani::proof]
#[kani::unwind(12)]
fn trig_small_total() {
    let raw = kani::any::<i8>() as i32;
    let mode = any_mode();
    let cosine: bool = kani::any();
    let r = if kani::any() {
        fx_sin_cos(raw, 0, cosine, mode)
    } else {
        dec_sin_cos(raw, 0, cosine, mode)
    };
    assert!(r >= -1 && r <= 1);
}

/// The reduction of a binary angle in turns never panics and is exact:
/// for every magnitude and every `F`, the count of quarter turns is below
/// 2^35, the rest is at most one half, and it is zero exactly when the
/// angle is a whole number of quarter turns.
#[kani::proof]
fn turns_fx_reduce_total() {
    let a: u32 = kani::any();
    let f: u32 = kani::any();
    kani::assume(f <= 30);
    let (q, _, g) = crate::trig::fx_quarters(a, f);
    assert!(q <= 1 << 34);
    assert!(g.hi < 1 << 63 || (g.hi == 1 << 63 && g.lo == 0));
    let whole = ((a as u64) << 2) & ((1 << f) - 1) == 0;
    assert!(g.is_zero() == whole);
}

/// The reduction of a decimal angle in turns never panics, in the working
/// format `Dec32<2>` and at the largest scale: the count of quarter turns
/// is at most four, the rest at most one half, and it is zero exactly when
/// the angle is a whole number of quarter turns.
#[kani::proof]
fn turns_dec_reduce_total() {
    let a: u32 = kani::any();
    let (scale, inv) = if kani::any() {
        (100, crate::trig::INV_POW10[2])
    } else {
        (1_000_000_000, crate::trig::INV_POW10[9])
    };
    let (q, _, g) = crate::trig::dec_quarters(a, scale, inv);
    assert!(q <= 4);
    assert!(g.hi < 1 << 63 || (g.hi == 1 << 63 && g.lo == 0));
    let whole = (4 * (a % scale) as u64) % scale as u64 == 0;
    assert!(g.is_zero() == whole);
}

/// A whole number of quarter turns gives 0, 1 or -1 exactly, in every
/// mode: every binary format with a quarter, and `Dec32<2>`, for every
/// count of quarters that fits.
#[kani::proof]
fn turns_quarters_exact() {
    let k = kani::any::<i8>() as i32;
    let cosine: bool = kani::any();
    let mode = any_mode();
    // sin, cos, -sin, -cos of zero.
    let unit = match (k + cosine as i32).rem_euclid(4) {
        1 => 1,
        3 => -1,
        _ => 0,
    };
    let f: u32 = kani::any();
    kani::assume(f >= 2 && f <= 30);
    if let Some(raw) = k.checked_mul(1 << (f - 2)) {
        assert!(fx_sin_cos_turns(raw, f, cosine, mode) == unit << f);
    }
    assert!(dec_sin_cos_turns(25 * k, 2, cosine, mode) == 100 * unit);
}

/// The sine and the cosine of an angle in turns never panic and stay
/// within one, for every 8-bit raw argument with three fraction bits
/// (eighths of a turn) and with one decimal (tenths), in every mode.
#[kani::proof]
#[kani::unwind(12)]
fn turns_small_total() {
    let raw = kani::any::<i8>() as i32;
    let mode = any_mode();
    let cosine: bool = kani::any();
    if kani::any() {
        let r = fx_sin_cos_turns(raw, 3, cosine, mode);
        assert!(r >= -8 && r <= 8);
    } else {
        let r = dec_sin_cos_turns(raw, 1, cosine, mode);
        assert!(r >= -10 && r <= 10);
    }
}

/// The fixed cases of the arctangent, in the working formats and every
/// mode: `None` at the origin, and zero for every point of the positive
/// `x` axis.
#[kani::proof]
fn atan2_fixed_cases() {
    let mode = any_mode();
    let x: i32 = kani::any();
    kani::assume(x > 0);
    let zero = Fx32::<24>::ZERO;
    assert!(zero.checked_atan2(zero, mode).is_none());
    assert!(zero.checked_atan2(Fx32::from_raw(x), mode) == Some(zero));
    let zero = Dec32::<2>::ZERO;
    assert!(zero.checked_atan2(zero, mode).is_none());
    assert!(zero.checked_atan2(Dec32::from_raw(x), mode) == Some(zero));
}

/// The index of the table of the arctangent never panics and is at most
/// 128, for every `lo <= hi <= 2^31` with `hi` not zero.
#[kani::proof]
#[kani::unwind(10)]
fn atan_quotient7_total() {
    let hi: u64 = kani::any();
    let lo: u64 = kani::any();
    kani::assume(hi >= 1 && hi <= 1 << 31 && lo <= hi);
    assert!(quotient7(lo, hi) <= 128);
}

/// It is `floor(128 lo / hi)`: the quotient `q` has `q hi <= 128 lo <
/// (q + 1) hi`, for 8-bit values at the bottom of the word or at its top
/// (shifted left by 23 bits). (The solver gets no answer on the product
/// of free words; the unit test covers those.)
#[kani::proof]
#[kani::unwind(10)]
fn atan_quotient7_small() {
    let shift = if kani::any() { 23 } else { 0 };
    let hi = (kani::any::<u8>() as u64) << shift;
    let lo = (kani::any::<u8>() as u64) << shift;
    kani::assume(hi >= 1 && lo <= hi);
    let q = quotient7(lo, hi);
    assert!(q * hi <= lo << 7 && lo << 7 < (q + 1) * hi);
}

/// The kernel of the arctangent never panics, for every pair of 4-bit
/// coordinates in every octant, at the scales of the working formats: the
/// interval is ordered and stays within `pi`.
#[kani::proof]
#[kani::unwind(10)]
fn atan_angle_small() {
    let hi: u64 = kani::any();
    let lo: u64 = kani::any();
    kani::assume(hi >= 1 && hi <= 15 && lo <= hi);
    // A step is 2^62 units, so the high word of pi steps is pi / 4 times
    // the scale: 13176794.6 for 2^24 and 78.5 for 100.
    let (scale, top) = if kani::any() {
        (fx_scale(24), 13_176_795)
    } else {
        match dec_scale(2) {
            Some(s) => (s, 79),
            None => return,
        }
    };
    let (low, high) = angle(lo, hi, kani::any(), kani::any(), scale);
    assert!(!high.lt(low));
    assert!(high.hi < top);
}

/// The eight directions are recognised exactly, for every pair of 64-bit
/// coordinates: a count of eighths of a turn in `-3..=4`, with the sign of
/// the ordinate, on an axis or a diagonal and nowhere else.
#[kani::proof]
fn atan_turns_eighths_total() {
    let (y, x): (i64, i64) = (kani::any(), kani::any());
    let on = (y == 0 || x == 0 || y.unsigned_abs() == x.unsigned_abs()) && (y != 0 || x != 0);
    match crate::atan::eighths(y, x) {
        Some(k) => {
            assert!(on && k >= -3 && k <= 4);
            assert!(k == 0 || k == 4 || (k < 0) == (y < 0));
            assert!((k == 0 || k == 4) == (y == 0));
        }
        None => assert!(!on),
    }
}

/// The fixed cases of the arctangent in turns, in the working formats and
/// every mode: `None` at the origin, and on the eight directions the whole
/// number of eighths of a turn, for every magnitude. An eighth of a turn
/// is 12.5 steps of `Dec32<2>`: either neighbour.
#[kani::proof]
fn atan_turns_fixed_cases() {
    let mode = any_mode();
    let a: i32 = kani::any();
    kani::assume(a > 0);
    // One direction, by its count of eighths of a turn.
    let k: i32 = kani::any();
    kani::assume(k >= -3 && k <= 4);
    let (y, x) = match k {
        0 => (0, a),
        1 => (a, a),
        2 => (a, 0),
        3 => (a, -a),
        4 => (0, -a),
        -3 => (-a, -a),
        -2 => (-a, 0),
        _ => (-a, a),
    };
    if kani::any() {
        let r = Fx32::<24>::from_raw(y).checked_atan2_turns(Fx32::from_raw(x), mode);
        assert!(r.map(|v| v.raw()) == Some(k << 21));
        assert!(
            Fx32::<24>::ZERO
                .checked_atan2_turns(Fx32::ZERO, mode)
                .is_none()
        );
    } else {
        // 12.5 steps to the eighth: either neighbour for an odd count.
        let r = Dec32::<2>::from_raw(y).checked_atan2_turns(Dec32::from_raw(x), mode);
        assert!(matches!(r, Some(v) if 2 * v.raw() >= 25 * k - 1 && 2 * v.raw() <= 25 * k + 1));
        assert!(k % 2 != 0 || r.map(|v| 2 * v.raw()) == Some(25 * k));
        assert!(
            Dec32::<2>::ZERO
                .checked_atan2_turns(Dec32::ZERO, mode)
                .is_none()
        );
    }
}

/// The arctangent in turns never panics and stays within half a turn, for
/// every pair of 4-bit coordinates, in the working formats and every
/// mode; `None` at the origin only.
#[kani::proof]
#[kani::unwind(10)]
fn atan_turns_small() {
    let (y, x): (i32, i32) = (kani::any(), kani::any());
    kani::assume(y >= -15 && y <= 15 && x >= -15 && x <= 15);
    let mode = any_mode();
    let (r, half) = if kani::any() {
        (crate::atan::fx_atan2_turns(y, x, 24, mode), 1 << 23)
    } else {
        (crate::atan::dec_atan2_turns(y, x, 2, mode), 50)
    };
    match r {
        Some(r) => assert!((y != 0 || x != 0) && r >= -half && r <= half),
        None => assert!(y == 0 && x == 0),
    }
}

/// The short kernel of the arctangent, in the largest formats that take
/// it, `Fx32<16>` and `Dec32<4>`: no panic for every pair of 4-bit signed
/// coordinates and every mode, `None` at the origin only, and a result
/// within `pi` steps (205 887.4 and 31 415.9), rounded outward.
#[kani::proof]
#[kani::unwind(10)]
fn atan_short_small() {
    let (y, x): (i32, i32) = (kani::any(), kani::any());
    kani::assume(y >= -15 && y <= 15 && x >= -15 && x <= 15);
    let mode = any_mode();
    let (r, top) = if kani::any() {
        (crate::atan::fx_atan2(y, x, 16, mode), 205_888)
    } else {
        (crate::atan::dec_atan2(y, x, 4, mode), 31_416)
    };
    match r {
        Some(r) => assert!((y != 0 || x != 0) && r >= -top && r <= top),
        None => assert!(y == 0 && x == 0),
    }
}

/// The same in turns: within half a turn, for every pair of 4-bit signed
/// coordinates and every mode.
#[kani::proof]
#[kani::unwind(10)]
fn atan_turns_short_small() {
    let (y, x): (i32, i32) = (kani::any(), kani::any());
    kani::assume(y >= -15 && y <= 15 && x >= -15 && x <= 15);
    let mode = any_mode();
    let (r, half) = if kani::any() {
        (crate::atan::fx_atan2_turns(y, x, 16, mode), 1 << 15)
    } else {
        (crate::atan::dec_atan2_turns(y, x, 4, mode), 5_000)
    };
    match r {
        Some(r) => assert!((y != 0 || x != 0) && r >= -half && r <= half),
        None => assert!(y == 0 && x == 0),
    }
}

/// The low-pass filter, from any state it can be in: with every sample and
/// the state between two bounds, the output and the next state stay between
/// them. By induction the output never leaves the range of the initial
/// value and of the samples, and the state never leaves 62 bits.
#[kani::proof]
fn low_pass_stays_between_its_inputs() {
    let shift: u32 = kani::any();
    kani::assume(shift <= 30);
    let (lo, hi, x): (i32, i32, i32) = (kani::any(), kani::any(), kani::any());
    kani::assume(lo <= x && x <= hi);
    let state: i64 = kani::any();
    kani::assume((lo as i64) << shift <= state && state <= (hi as i64) << shift);
    let mut filter = LowPass::<16>::with_state(state, shift, any_mode());
    let before = filter.value().raw();
    assert!(lo <= before && before <= hi);
    let y = filter.update(Fx32::from_raw(x)).raw();
    assert!(lo <= y && y <= hi);
    assert!((lo as i64) << shift <= filter.state() && filter.state() <= (hi as i64) << shift);
}

/// The low-pass filter under a constant input, for the shifts 0, 1, 4 and
/// 30 (a symbolic shift did not finish): the distance of the state to
/// the input never grows nor changes side, it shrinks whenever the output is
/// not yet the input, and an output equal to the input stays.
#[kani::proof]
fn low_pass_approaches_a_constant_input() {
    let shift: u32 = match kani::any::<u8>() % 4 {
        0 => 0,
        1 => 1,
        2 => 4,
        _ => 30,
    };
    let (y0, x): (i32, i32) = (kani::any(), kani::any());
    let (lo, hi) = (if y0 < x { y0 } else { x }, if y0 < x { x } else { y0 });
    let state: i64 = kani::any();
    kani::assume((lo as i64) << shift <= state && state <= (hi as i64) << shift);
    let target = (x as i64) << shift;
    let mut filter = LowPass::<16>::with_state(state, shift, any_mode());
    let before = filter.value().raw();
    let after = filter.update(Fx32::from_raw(x)).raw();
    let (e0, e1) = (state - target, filter.state() - target);
    if before == x {
        assert!(e1 == e0 && after == x);
    } else if e0 > 0 {
        assert!(0 <= e1 && e1 < e0 && x <= after && after <= before);
    } else {
        assert!(e0 < e1 && e1 <= 0 && before <= after && after <= x);
    }
}

/// The moving average over three samples, for five samples of any value:
/// before the window is full it is the mean of what was received, then the
/// mean of the last three, the quotient that `div_round` gives.
#[kani::proof]
#[kani::unwind(6)]
fn moving_average_window_3() {
    let xs: [i32; 5] = kani::any();
    let mode = any_mode();
    let mut mean = MovingAverage::<16, 3>::new();
    assert!(mean.value(mode).is_none());
    let mut k = 0;
    while k < 5 {
        mean.update(Fx32::from_raw(xs[k]));
        k += 1;
        let (count, sum) = match k {
            1 => (1i64, xs[0] as i64),
            2 => (2, xs[0] as i64 + xs[1] as i64),
            _ => (3, xs[k - 3] as i64 + xs[k - 2] as i64 + xs[k - 1] as i64),
        };
        assert!(mean.len() as i64 == count);
        let Some(q) = mean.value(mode) else {
            unreachable!()
        };
        // The rounded quotient of the definition, proved on its own
        // (`div_round_total`, `div_round_spec_8`).
        assert!(div_round(sum, count, mode) == Some(q.raw() as i64));
    }
}

/// The integrator with limits of any value, for three steps (1/1024, 0.75
/// and 1): from any sum it can hold and for any sample, the sum stays
/// within its limits and the value read stays within the limits given;
/// it is the product of the sum and of the step, rounded as `div_round`.
#[kani::proof]
fn integrator_within_limits() {
    let (min, max, x): (i32, i32, i32) = (kani::any(), kani::any(), kani::any());
    kani::assume(min <= 0 && 0 <= max);
    let (min, max) = (Fx32::<16>::from_raw(min), Fx32::<16>::from_raw(max));
    let (built, step, bits) = match kani::any::<u8>() % 3 {
        0 => (
            Integrator::new(Fx32::<10>::from_raw(1), min, max),
            1i64,
            10u32,
        ),
        1 => (Integrator::new(Fx32::<2>::from_raw(3), min, max), 3, 2),
        _ => (Integrator::new(Fx32::<0>::from_raw(1), min, max), 1, 0),
    };
    // Refused exactly when no whole step fits on either side.
    let room = (max.raw() as i64) << bits >= step || (min.raw() as i64) << bits <= -step;
    let Some(integral) = built else {
        assert!(!room);
        return;
    };
    let (zero, lo, hi) = integral.sums();
    assert!(room && zero == 0 && lo <= 0 && 0 <= hi && lo < hi);
    // The limits are the extreme sums inside the limits given.
    assert!(
        lo * step >= (min.raw() as i64) << bits && (lo - 1) * step < (min.raw() as i64) << bits
    );
    assert!(
        hi * step <= (max.raw() as i64) << bits && (hi + 1) * step > (max.raw() as i64) << bits
    );
    let sum: i64 = kani::any();
    kani::assume(lo <= sum && sum <= hi);
    let mut integral = integral.with_sum(sum);
    integral.saturating_update(Fx32::from_raw(x));
    let (sum, _, _) = integral.sums();
    assert!(lo <= sum && sum <= hi);
    let mode = any_mode();
    let y = integral.value(mode).raw();
    assert!(min.raw() <= y && y <= max.raw());
    // The rounded quotient of the definition (`div_round_total`,
    // `div_round_spec_8`).
    assert!(div_round(sum * step, 1i64 << bits, mode) == Some(y as i64));
}

/// The integrator for every step, limits and sample of any value: building
/// it, one update from the centre and from each limit, and reading it do
/// not panic; it is refused exactly for a step that is not positive, for
/// limits that do not hold zero, and for limits that hold no whole step.
#[kani::proof]
fn integrator_total() {
    let (dt, min, max, x): (i32, i32, i32, i32) =
        (kani::any(), kani::any(), kani::any(), kani::any());
    let built = Integrator::new(
        Fx32::<30>::from_raw(dt),
        Fx32::<16>::from_raw(min),
        Fx32::<16>::from_raw(max),
    );
    let room = (max as i64) << 30 >= dt as i64 || (min as i64) << 30 <= -(dt as i64);
    let Some(integral) = built else {
        assert!(dt <= 0 || min > 0 || max < 0 || !room);
        return;
    };
    assert!(dt > 0 && min <= 0 && 0 <= max && room);
    let (_, lo, hi) = integral.sums();
    assert!(lo <= 0 && 0 <= hi && lo < hi);
    let start = match kani::any::<u8>() % 3 {
        0 => 0,
        1 => lo,
        _ => hi,
    };
    let mut integral = integral.with_sum(start);
    integral.saturating_update(Fx32::from_raw(x));
    let _ = integral.value(any_mode());
}

/// Building and resetting the low-pass filter, for every shift, value and
/// mode: refused exactly above a shift of 30; the output is the value
/// given, and the state is that value times `2^shift`, the base case of
/// the two proofs above.
#[kani::proof]
fn low_pass_new_total() {
    let (shift, y0, y1): (u32, i32, i32) = (kani::any(), kani::any(), kani::any());
    let Some(mut filter) = LowPass::<16>::new(shift, Fx32::from_raw(y0), any_mode()) else {
        assert!(shift > 30);
        return;
    };
    assert!(shift <= 30);
    assert!(filter.state() == (y0 as i64) << shift && filter.value().raw() == y0);
    filter.reset(Fx32::from_raw(y1));
    assert!(filter.state() == (y1 as i64) << shift && filter.value().raw() == y1);
}

/// Is `q` the rounding of `n / d` per `mode`, for `d > 0`? The definition
/// of each mode, read on the remainder `n - q d`.
fn is_rounded_wide(n: i128, d: i128, mode: Rounding, q: i128) -> bool {
    let r = n - q * d;
    let mag = if r < 0 { -r } else { r };
    match mode {
        Rounding::Floor => 0 <= r && r < d,
        Rounding::Ceil => -d < r && r <= 0,
        Rounding::Trunc => mag < d && (r == 0 || (r < 0) == (n < 0)),
        _ if mag > d - mag => false,
        _ if mag < d - mag => true,
        Rounding::NearestTiesAway => (r < 0) != (n < 0),
        Rounding::NearestTiesUp => r < 0,
        _ => q % 2 == 0,
    }
}

/// The 128-bit division kernel on small operands, every 8-bit dividend by
/// every divisor from 1 to 15: the result is the rounding the mode defines.
/// (A 128-bit division is costly to prove; the tests cover the wide operands.)
#[kani::proof]
fn wide_div_round_small() {
    let n = kani::any::<i8>() as i128;
    let d = kani::any::<u8>() as i128;
    kani::assume(0 < d && d <= 15);
    let mode = any_mode();
    assert!(is_rounded_wide(n, d, mode, div_round_wide(n, d, mode)));
}

/// The 128-bit shift kernel for every dividend of up to 126 bits and every
/// shift: the result is the rounding the mode defines for `n / 2^k`.
#[kani::proof]
fn wide_shr_round_definition() {
    let n: i128 = kani::any();
    kani::assume(-(1i128 << 126) <= n && n <= 1i128 << 126);
    let k: u32 = kani::any();
    kani::assume(k <= 126);
    let mode = any_mode();
    let q = shr_round_wide(n, k, mode);
    // The remainder n - q 2^k, without a multiplication.
    let r = n - (q << k);
    let d = 1i128 << k;
    let mag = if r < 0 { -r } else { r };
    let ok = match mode {
        Rounding::Floor => 0 <= r && r < d,
        Rounding::Ceil => -d < r && r <= 0,
        Rounding::Trunc => mag < d && (r == 0 || (r < 0) == (n < 0)),
        _ if mag > d - mag => false,
        _ if mag < d - mag => true,
        Rounding::NearestTiesAway => (r < 0) != (n < 0),
        Rounding::NearestTiesUp => r < 0,
        _ => q & 1 == 0,
    };
    assert!(ok);
}

/// The two range functions, for every `i128`.
#[kani::proof]
fn wide_fit_and_sat() {
    let x: i128 = kani::any();
    let inside = i64::MIN as i128 <= x && x <= i64::MAX as i128;
    match fit_i64(x) {
        Some(v) => assert!(inside && v as i128 == x && sat_i64(x) == v),
        None => assert!(!inside && sat_i64(x) == if x < 0 { i64::MIN } else { i64::MAX }),
    }
}

/// The exact operations of the 64-bit types, for every pair of `i64`: each
/// checked form is the 128-bit result where it fits 64 bits and `None`
/// elsewhere, each saturating form is that result clamped, and the passage
/// to and from 32 bits keeps the raw value.
#[kani::proof]
fn wide_exact_ops_total() {
    let (a, b): (i64, i64) = (kani::any(), kani::any());
    let (sum, diff) = (a as i128 + b as i128, a as i128 - b as i128);
    let (x, y) = (Fx64::<32>::from_raw(a), Fx64::<32>::from_raw(b));
    assert!(x.checked_add(y).map(Fx64::raw) == fit_i64(sum));
    assert!(x.checked_sub(y).map(Fx64::raw) == fit_i64(diff));
    assert!(x.saturating_add(y).raw() == sat_i64(sum));
    assert!(x.saturating_sub(y).raw() == sat_i64(diff));
    assert!(x.checked_neg().map(Fx64::raw) == fit_i64(-(a as i128)));
    assert!(x.checked_abs().map(Fx64::raw) == fit_i64((a as i128).abs()));
    let (x, y) = (Dec64::<9>::from_raw(a), Dec64::<9>::from_raw(b));
    assert!(x.checked_add(y).map(Dec64::raw) == fit_i64(sum));
    assert!(x.checked_sub(y).map(Dec64::raw) == fit_i64(diff));
    assert!(x.saturating_add(y).raw() == sat_i64(sum));
    assert!(x.saturating_sub(y).raw() == sat_i64(diff));
    assert!(x.checked_neg().map(Dec64::raw) == fit_i64(-(a as i128)));
    assert!(x.checked_abs().map(Dec64::raw) == fit_i64((a as i128).abs()));
    let inside = i32::MIN as i64 <= a && a <= i32::MAX as i64;
    let narrow = x.checked_to_dec32();
    assert!(narrow.is_some() == inside);
    if let Some(v) = narrow {
        assert!(v.to_dec64().raw() == a);
    }
    let narrow = Fx64::<30>::from_raw(a).checked_to_fx32();
    assert!(narrow.is_some() == inside);
    if let Some(v) = narrow {
        assert!(v.to_fx64().raw() == a);
    }
}

/// The integer operations of the 64-bit types, for every `i64`: no panic;
/// an integer becomes a value exactly when its multiple of the scale fits;
/// a change to more bits or digits is the exact multiple or `None`, and a
/// change to fewer always has a result.
#[kani::proof]
fn wide_scaling_total() {
    let a: i64 = kani::any();
    let mode = any_mode();
    let wide = (a as i128) << 32;
    assert!(Fx64::<32>::checked_from_int(a).map(Fx64::raw) == fit_i64(wide));
    assert!(Dec64::<9>::checked_from_int(a).map(Dec64::raw) == fit_i64(a as i128 * 1_000_000_000));
    let x = Fx64::<16>::from_raw(a);
    assert!(x.checked_rescale::<48>(mode).map(Fx64::raw) == fit_i64(wide));
    assert!(x.checked_rescale::<3>(mode).is_some());
    let x = Dec64::<2>::from_raw(a);
    assert!(x.checked_rescale::<5>(mode).map(Dec64::raw) == fit_i64(a as i128 * 1000));
    assert!(x.checked_rescale::<1>(mode).is_some());
    let _ = Fx64::<62>::from_raw(a).round_to_int(mode);
}

/// The integer factors of the 64-bit types, for every pair of `i64`: no
/// panic, and the product is the 128-bit one where it fits.
#[kani::proof]
fn wide_int_factors_total() {
    let (a, b): (i64, i64) = (kani::any(), kani::any());
    let x = Fx64::<32>::from_raw(a);
    let fits = x.checked_mul_int(b).is_some();
    assert!(fits == Dec64::<9>::from_raw(a).checked_mul_int(b).is_some());
    assert!(fits == a.checked_mul(b).is_some());
    let _ = x.checked_div_int(b, any_mode());
    let _ = Dec64::<9>::from_raw(a).checked_div_int(b, any_mode());
    let _ = Dec64::<18>::from_raw(a).round_to_int(any_mode());
}

/// The product of two `Fx64<32>`, for every pair of `i64`: no panic, and
/// the two forms agree: the checked value is the saturating one, and where
/// it is `None` the saturating one is the end of the range on the side of
/// the sign. (That `None` occurs exactly out of range is tested, not proved.)
#[kani::proof]
fn fx64_mul_total() {
    let (a, b): (i64, i64) = (kani::any(), kani::any());
    let mode = any_mode();
    let (x, y) = (Fx64::<32>::from_raw(a), Fx64::<32>::from_raw(b));
    let clamped = x.saturating_mul(y, mode).raw();
    match x.checked_mul(y, mode) {
        Some(v) => assert!(v.raw() == clamped),
        None => assert!(
            clamped
                == if (a < 0) == (b < 0) {
                    i64::MAX
                } else {
                    i64::MIN
                }
        ),
    }
}

/// Products and quotients of the 64-bit types on 8-bit raw values, in
/// eighths (`Fx64<3>`) and in tenths (`Dec64<1>`): the rounding the mode
/// defines, and `None` exactly for a zero divisor.
#[kani::proof]
fn wide_mul_div_small() {
    let (a, b): (i8, i8) = (kani::any(), kani::any());
    let (wa, wb) = (a as i128, b as i128);
    let mode = any_mode();
    let (x, y) = (Fx64::<3>::from_raw(a as i64), Fx64::<3>::from_raw(b as i64));
    let Some(p) = x.checked_mul(y, mode) else {
        unreachable!()
    };
    assert!(is_rounded_wide(wa * wb, 8, mode, p.raw() as i128));
    let (u, v) = (
        Dec64::<1>::from_raw(a as i64),
        Dec64::<1>::from_raw(b as i64),
    );
    let Some(p) = u.checked_mul(v, mode) else {
        unreachable!()
    };
    assert!(is_rounded_wide(wa * wb, 10, mode, p.raw() as i128));
    let s = if b < 0 { -1 } else { 1 };
    match (x.checked_div(y, mode), u.checked_div(v, mode)) {
        (Some(q), Some(r)) => {
            assert!(b != 0);
            assert!(is_rounded_wide(s * wa * 8, s * wb, mode, q.raw() as i128));
            assert!(is_rounded_wide(s * wa * 10, s * wb, mode, r.raw() as i128));
        }
        (None, None) => assert!(b == 0),
        _ => unreachable!(),
    }
}

/// Both conversions between `Dec64<2>` and `Fx64<5>` on 16-bit raw values:
/// the rounding the mode defines, never out of range.
#[kani::proof]
fn wide_conversions_small() {
    let a = kani::any::<i16>() as i64;
    let mode = any_mode();
    let Some(x) = Dec64::<2>::from_raw(a).checked_to_fx::<5>(mode) else {
        unreachable!()
    };
    assert!(is_rounded_wide(a as i128 * 32, 100, mode, x.raw() as i128));
    assert!(Dec64::<2>::from_raw(a).saturating_to_fx::<5>(mode).raw() == x.raw());
    let Some(y) = Fx64::<5>::from_raw(a).checked_to_dec::<2>(mode) else {
        unreachable!()
    };
    assert!(is_rounded_wide(a as i128 * 100, 32, mode, y.raw() as i128));
    assert!(Fx64::<5>::from_raw(a).saturating_to_dec::<2>(mode).raw() == y.raw());
}

/// Decimal text into a binary value, every text of up to four bytes and
/// every mode: no panic and no read out of bounds, for a 32-bit and a
/// 64-bit format; a text is refused by both or by neither, with the same
/// error, an accepted one is at least one character long, and the two
/// values agree, since every value of four characters fits both.
#[kani::proof]
#[kani::unwind(6)]
fn fx_parse_total() {
    let bytes: [u8; 4] = kani::any();
    let len: usize = kani::any();
    kani::assume(len <= 4);
    let mode = any_mode();
    if let Some(head) = bytes.get(..len) {
        if let Ok(text) = core::str::from_utf8(head) {
            match (Fx32::<16>::parse(text, mode), Fx64::<16>::parse(text, mode)) {
                (Ok(narrow), Ok(wide)) => {
                    assert!(len > 0);
                    assert!(wide.raw() == narrow.raw() as i64);
                }
                (Err(narrow), Err(wide)) => assert!(narrow == wide),
                _ => unreachable!(),
            }
        }
    }
}

/// The fraction of a decimal text times a power of two, every fraction of
/// three digits: the integer part of the product and the comparison of its
/// fractional part with a half are those of the exact product
/// `0.abc * 2^bits = abc * 2^bits / 1000`, for the 32-bit kernel with 24
/// bits and for the 64-bit kernel with 40.
#[kani::proof]
#[kani::unwind(5)]
fn scale_fraction_exact() {
    let digits: [u8; 3] = kani::any();
    kani::assume(digits[0] <= 9 && digits[1] <= 9 && digits[2] <= 9);
    let text = [b'0' + digits[0], b'0' + digits[1], b'0' + digits[2]];
    let value = digits[0] as u64 * 100 + digits[1] as u64 * 10 + digits[2] as u64;
    let class = |rem: u64| match (rem, (2 * rem).cmp(&1000)) {
        (0, _) => 0u8,
        (_, core::cmp::Ordering::Less) => 1,
        (_, core::cmp::Ordering::Equal) => 2,
        (_, core::cmp::Ordering::Greater) => 3,
    };
    let exact = value << 24;
    let (carry, quarters) = scale_fraction(&text, 24);
    assert!(carry == exact / 1000 && quarters == class(exact % 1000));
    let exact = value << 40;
    let (carry, quarters) = scale_fraction_wide(&text, 40);
    assert!(carry == (exact / 1000) as u128 && quarters == class(exact % 1000));
}

/// The decimal value shown for a 64-bit binary one. Every `i64`: no panic
/// at the largest scaling (eighteen digits) with the largest shift and with
/// none, and the exact value where no bit is dropped. 16-bit raw values:
/// the rounding the mode defines. (The value on a full 64-bit operand with a
/// shift that drops bits is tested, not proved.)
#[kani::proof]
fn fx64_display_bound() {
    let raw: i64 = kani::any();
    let mode = any_mode();
    // Whole numbers with eighteen digits: the widest value held.
    let shown = Fx64::<0>::from_raw(raw).display::<18>(mode).scaled();
    assert!(shown == (raw as i128) * 1_000_000_000_000_000_000);
    // No digit asked for: the rounding of `round_to_int`, never a panic.
    let shown = Fx64::<62>::from_raw(raw).display::<0>(mode).scaled();
    assert!(shown == Fx64::<62>::from_raw(raw).round_to_int(mode) as i128);
    let small = kani::any::<i16>() as i64;
    let shown = Fx64::<5>::from_raw(small).display::<2>(mode).scaled();
    assert!(is_rounded_wide(small as i128 * 100, 32, mode, shown));
    // Five fractional bits fit in five digits: exact.
    let shown = Fx64::<5>::from_raw(small).display::<5>(mode).scaled();
    assert!(shown * 32 == small as i128 * 100_000);
}

/// Parsing a `Dec64` never panics and never reads out of bounds, for every
/// text of up to four bytes, and reads what `Dec32` reads.
#[kani::proof]
#[kani::unwind(6)]
fn dec64_parse_total() {
    let bytes: [u8; 4] = kani::any();
    let len: usize = kani::any();
    kani::assume(len <= 4);
    if let Some(head) = bytes.get(..len) {
        if let Ok(text) = core::str::from_utf8(head) {
            match (Dec64::<2>::parse(text), Dec32::<2>::parse(text)) {
                (Ok(wide), Ok(narrow)) => assert!(wide.raw() == narrow.raw() as i64),
                (Err(wide), Err(narrow)) => assert!(wide == narrow),
                _ => unreachable!(),
            }
        }
    }
}

/// The 64-bit interpolation kernel on 8-bit ends and weights with a
/// denominator up to 8: the result is the exact value
/// `y0 + (y1 - y0) * num / den` rounded per the definition of each mode,
/// and lies between the ends. (Under the model checker the division of the
/// product is the plain one; the reciprocal that replaces it is compared
/// with the division by the unit tests of `src/convert.rs`.)
#[kani::proof]
fn wide_interp_round_spec_8() {
    let (y0, y1) = (kani::any::<i8>() as i64, kani::any::<i8>() as i64);
    let den = kani::any::<u8>() as u64;
    let num = kani::any::<u8>() as u64;
    kani::assume(0 < den && den <= 8 && num <= den);
    let mode = any_mode();
    let r = interp_round_run(y0, y1, num, den, mode);
    let (lo, hi) = if y0 <= y1 { (y0, y1) } else { (y1, y0) };
    assert!(lo <= r && r <= hi);
    // Exact value n / d, compared with r by cross-multiplication.
    let d = den as i64;
    let n = y0 * d + (y1 - y0) * num as i64;
    match mode {
        Rounding::Floor => assert!(r * d <= n && n < (r + 1) * d),
        Rounding::Ceil => assert!((r - 1) * d < n && n <= r * d),
        Rounding::Trunc => {
            if n >= 0 {
                assert!(r * d <= n && n < (r + 1) * d);
            } else {
                assert!((r - 1) * d < n && n <= r * d);
            }
        }
        Rounding::NearestTiesAway | Rounding::NearestTiesEven | Rounding::NearestTiesUp => {
            let twice = 2 * (n - r * d);
            assert!(-d <= twice && twice <= d);
            if twice == d {
                // The value is r + 1/2 and r was kept: the tie went down.
                match mode {
                    Rounding::NearestTiesAway => assert!(n < 0),
                    Rounding::NearestTiesEven => assert!(r % 2 == 0),
                    _ => assert!(false),
                }
            }
            if twice == -d {
                // The value is r - 1/2: the tie went up.
                match mode {
                    Rounding::NearestTiesAway => assert!(n > 0),
                    Rounding::NearestTiesEven => assert!(r % 2 == 0),
                    _ => {}
                }
            }
        }
    }
}

/// The same kernel at the ends of the range, where the slope does not fit
/// an `i64`: from the smallest value to the largest and back, for every
/// weight with a denominator up to 8, the result is between the ends and
/// the weight one gives the far end.
#[kani::proof]
fn wide_interp_round_full_slope() {
    let rising: bool = kani::any();
    let (y0, y1) = if rising {
        (i64::MIN, i64::MAX)
    } else {
        (i64::MAX, i64::MIN)
    };
    let den = kani::any::<u8>() as u64;
    let num = kani::any::<u8>() as u64;
    kani::assume(0 < den && den <= 8 && num <= den);
    let r = interp_round_run(y0, y1, num, den, any_mode());
    if num == 0 {
        assert!(r == y0);
    }
    if num == den {
        assert!(r == y1);
    }
}

/// Interpolation with a weight in the 64-bit binary type never panics and
/// stays between its ends, for every pair of `i64` ends and every `i64`
/// weight: `None` exactly outside `[0, 1]`. `Fx64<32>` with a `Fx64<8>`
/// weight.
#[kani::proof]
fn fx64_lerp_total() {
    let (a, b, t): (i64, i64, i64) = (kani::any(), kani::any(), kani::any());
    let mode = any_mode();
    let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
    let fx = Fx64::<32>::from_raw(a).checked_lerp(Fx64::from_raw(b), Fx64::<8>::from_raw(t), mode);
    match fx {
        Some(r) => assert!(0 <= t && t <= 256 && lo <= r.raw() && r.raw() <= hi),
        None => assert!(t < 0 || t > 256),
    }
}

/// The same for the decimal type, `Dec64<4>` with a `Dec64<2>` weight, on
/// 16-bit ends: the division by the scale is a chain of 64-bit products,
/// which the solver does not finish on free 64-bit ends. `None` exactly
/// outside `[0, 1]`, for every `i64` weight.
#[kani::proof]
fn dec64_lerp_small() {
    let (a, b) = (kani::any::<i16>() as i64, kani::any::<i16>() as i64);
    let t: i64 = kani::any();
    let mode = any_mode();
    let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
    let dec =
        Dec64::<4>::from_raw(a).checked_lerp(Dec64::from_raw(b), Dec64::<2>::from_raw(t), mode);
    match dec {
        Some(r) => assert!(0 <= t && t <= 100 && lo <= r.raw() && r.raw() <= hi),
        None => assert!(t < 0 || t > 100),
    }
}

/// Table lookup on the 64-bit types never panics and never reads out of
/// bounds, for every table of up to four entries with arbitrary 8-bit
/// contents (sorted or not, lengths equal or not) and every 8-bit abscissa;
/// a result is the value of an entry at that abscissa, or lies between the
/// values of two adjacent entries whose points bracket it. The search and
/// the bounds do not depend on the width of the values; 8 bits keep the
/// division within the solver's reach.
#[kani::proof]
#[kani::unwind(6)]
fn interp64_total() {
    let xs: [i8; 4] = kani::any();
    let ys: [i8; 4] = kani::any();
    let (nx, ny): (usize, usize) = (kani::any(), kani::any());
    kani::assume(nx <= 4 && ny <= 4);
    let x = kani::any::<i8>() as i64;
    let fx = xs.map(|v| Fx64::<8>::from_raw(v as i64));
    let fy = ys.map(|v| Fx64::<40>::from_raw(v as i64));
    let got = Fx64::<8>::from_raw(x).checked_interp(&fx[..nx], &fy[..ny], any_mode());
    if nx == 0 || nx != ny {
        assert!(got.is_none());
    }
    if let Some(r) = got {
        let r = r.raw();
        let mut inside = false;
        let mut i = 0;
        while i < ny {
            if xs[i] as i64 == x && r == ys[i] as i64 {
                inside = true;
            }
            if i + 1 < ny {
                let (p, q) = (ys[i] as i64, ys[i + 1] as i64);
                let brackets = xs[i] as i64 <= x && x <= xs[i + 1] as i64;
                if brackets && ((p <= r && r <= q) || (q <= r && r <= p)) {
                    inside = true;
                }
            }
            i += 1;
        }
        assert!(inside);
    }
}

/// The 128-bit high product from three 64-bit ones, on operands whose
/// limbs are 8-bit values placed at the bottom or at the top of each limb:
/// the true high half of the product less 0, 1 or 2. (The solver gets no
/// answer on four free 64-bit limbs; the unit test covers those.)
#[kani::proof]
fn wide_mul_high_small_limbs() {
    let limb = |top: bool| (kani::any::<u8>() as u64) << if top { 56 } else { 0 };
    let (ta, tb): (bool, bool) = (kani::any(), kani::any());
    let a = U128 {
        hi: limb(ta),
        lo: limb(!ta),
    };
    let b = U128 {
        hi: limb(tb),
        lo: limb(!tb),
    };
    let got = a.mul_high(b);
    // The true high half: a.hi * b.hi, plus the carries of the rest.
    let (ah, al, bh, bl) = (a.hi as u128, a.lo as u128, b.hi as u128, b.lo as u128);
    let cross = ah * bl + al * bh + ((al * bl) >> 64);
    let want = ah * bh + (cross >> 64);
    let got = ((got.hi as u128) << 64) | got.lo as u128;
    assert!(got <= want && want - got <= 2);
}

/// The narrow product of the 32-bit logarithm never panics, for every
/// 128-bit value and every multiplier of 96 bits.
#[kani::proof]
fn wide_mul_shr94_total() {
    let a = U128 {
        hi: kani::any(),
        lo: kani::any(),
    };
    let _ = a.mul_shr94(kani::any(), kani::any());
}

/// The narrow product is the product shifted by 94 bits, on operands
/// whose limbs are 8-bit values placed at the bottom or at the top of each
/// limb, the high limb of the first one below 2^62. (As for
/// `wide_mul_high_small_limbs`, the solver gets no answer on free limbs;
/// the unit test covers those.)
#[kani::proof]
fn wide_mul_shr94_small_limbs() {
    let (ta, tb): (bool, bool) = (kani::any(), kani::any());
    let a = U128 {
        hi: (kani::any::<u8>() as u64) << if ta { 54 } else { 0 },
        lo: (kani::any::<u8>() as u64) << if ta { 0 } else { 56 },
    };
    let r_lo = (kani::any::<u8>() as u64) << if tb { 56 } else { 0 };
    let r_hi = (kani::any::<u8>() as u32) << if tb { 0 } else { 24 };
    let got = a.mul_shr94(r_lo, r_hi);
    // The product, on its three words of 64 bits and the one above.
    let (ah, al) = (a.hi as u128, a.lo as u128);
    let (rh, rl) = (r_hi as u128, r_lo as u128);
    let mid = ah * rl + al * rh + ((al * rl) >> 64);
    let want = ((ah * rh) << 34) + (mid >> 30);
    let got = ((got.hi as u128) << 64) | got.lo as u128;
    assert!(got == want);
}

/// The 64-bit exponentials at their exact points, for every integer
/// argument of an 8-bit range and every mode: `2^n` is the exact power
/// when it is representable, `None` above the range and zero or one step
/// far below it; `10^n` in decimal is the exact power when representable;
/// `e^0` is one. (The value for a fractional argument is established by
/// the tests.)
#[kani::proof]
#[kani::unwind(20)]
fn exp64_exact_points() {
    let n = kani::any::<i8>() as i64;
    let mode = any_mode();
    // Fx64<32>: 2^n is representable for -32 <= n <= 30.
    let fx = Fx64::<32>::from_raw(n << 32).checked_exp2(mode);
    if n >= 31 {
        assert!(fx.is_none());
    } else if n >= -32 {
        assert!(fx.unwrap().raw() == 1 << (n + 32));
    } else if n <= -34 {
        assert!(fx.unwrap().raw() == matches!(mode, Rounding::Ceil) as i64);
    }
    // Dec64<2>: 2^n * 100 is an integer for n >= -2 and fits for n <= 56.
    let dec = Dec64::<2>::from_raw(n * 100);
    let p2 = dec.checked_exp2(mode);
    if n >= 57 {
        assert!(p2.is_none());
    } else if n >= 0 {
        assert!(p2.unwrap().raw() == 100 << n);
    } else if n >= -2 {
        assert!(p2.unwrap().raw() == 100 >> -n);
    }
    // 10^n * 100 = 10^(n + 2): representable for -2 <= n <= 16.
    let p10 = dec.checked_exp10(mode);
    if n >= 17 {
        assert!(p10.is_none());
    } else if n >= -2 {
        let mut want = 1i64;
        let mut i = 0;
        while i < n + 2 {
            want *= 10;
            i += 1;
        }
        assert!(p10.unwrap().raw() == want);
    }
    if n == 0 {
        assert!(Fx64::<32>::from_raw(0).checked_exp(mode).unwrap().raw() == 1 << 32);
        assert!(dec.checked_exp(mode).unwrap().raw() == 100);
        assert!(Fx64::<32>::from_raw(0).checked_exp10(mode).unwrap().raw() == 1 << 32);
    }
}

/// The final rounding of the 64-bit exponentials never panics, for every
/// exponent, every scale of a format and every mode, on an exact power
/// (the fraction zero): no shift count leaves its range. The result is
/// `None` from the exponent 64 on, and zero or one step from -130 down.
#[kani::proof]
fn exp64_round_total() {
    let k: i64 = kani::any();
    let scale: u64 = kani::any();
    kani::assume(scale >= 1 && scale < 1 << 63);
    let exact: bool = kani::any();
    let mode = any_mode();
    let zero = U128 { hi: 0, lo: 0 };
    let got = exp64::exp2_round(k, zero, scale, exact, mode);
    if k >= 64 {
        assert!(got.is_none());
    }
    if k <= -130 {
        assert!(got == Some(matches!(mode, Rounding::Ceil) as i64));
    }
    if let Some(r) = got {
        assert!(r >= 0);
    }
}

/// The reduction of the 64-bit exponentials never panics, for every
/// magnitude of a raw argument, every normalised constant and every shift
/// the formats use (126 to 190): the integer part is within 1001 of zero
/// and has the sign of the argument.
#[kani::proof]
fn exp64_reduce_total() {
    let mag: u64 = kani::any();
    let mant = U128 {
        hi: kani::any(),
        lo: kani::any(),
    };
    let shift: u32 = kani::any();
    kani::assume(mant.hi >= 1 << 63);
    kani::assume(shift >= 126 && shift <= 190);
    let neg: bool = kani::any();
    let (k, _) = exp64::exp2_reduce(neg, mag, mant, shift);
    assert!(-1001 <= k && k <= 1000);
    assert!(if neg { k < 0 } else { k >= 0 });
}

/// The kernel of the 64-bit exponentials never panics, for every 128-bit
/// fraction: no index out of the tables, no overflow in the polynomial.
/// The mantissa is at least 2^126 and below 2^128. (Its value is
/// established by the tests.)
#[kani::proof]
#[kani::unwind(9)]
fn exp64_kernel_total() {
    let frac = U128 {
        hi: kani::any(),
        lo: kani::any(),
    };
    let m = exp64::exp2_frac(frac);
    assert!(m.hi >= 1 << 62);
}

/// The 64-bit logarithms at their exact points: `log2` of every power of
/// two of `Fx64<32>` and of `Dec64<2>`, `log10` of every power of ten,
/// `ln 1`, for every mode. (The value elsewhere is established by the
/// tests.)
#[kani::proof]
#[kani::unwind(21)]
fn log64_exact_points() {
    let mode = any_mode();
    let e: u32 = kani::any();
    kani::assume(e <= 62);
    // Fx64<32>: 2^e / 2^32 = 2^(e - 32), and e - 32 is always a value.
    let got = Fx64::<32>::from_raw(1 << e).checked_log2(mode);
    assert!(got.unwrap().raw() == (e as i64 - 32) << 32);
    // Dec64<2>: 100 * 2^e fits for e <= 56; 2^-1 = 0.50 and 2^-2 = 0.25.
    if e <= 56 {
        let got = Dec64::<2>::from_raw(100 << e).checked_log2(mode);
        assert!(got.unwrap().raw() == e as i64 * 100);
    }
    assert!(Dec64::<2>::from_raw(50).checked_log2(mode).unwrap().raw() == -100);
    assert!(Dec64::<2>::from_raw(25).checked_log2(mode).unwrap().raw() == -200);
    // 10^k / 100 = 10^(k - 2).
    let k: u32 = kani::any();
    kani::assume(k <= 18);
    let mut p = 1i64;
    let mut i = 0;
    while i < k {
        p *= 10;
        i += 1;
    }
    let got = Dec64::<2>::from_raw(p).checked_log10(mode);
    assert!(got.unwrap().raw() == (k as i64 - 2) * 100);
    if k <= 9 {
        let got = Fx64::<32>::from_raw(p << 32).checked_log10(mode);
        assert!(got.unwrap().raw() == (k as i64) << 32);
    }
    assert!(Fx64::<32>::ONE.checked_ln(mode).unwrap().raw() == 0);
    assert!(Dec64::<2>::from_raw(100).checked_ln(mode).unwrap().raw() == 0);
}

/// Zero and the negative values have no 64-bit logarithm, in the finest
/// formats and every mode.
#[kani::proof]
#[kani::unwind(21)]
fn log64_of_non_positive_is_none() {
    let raw: i64 = kani::any();
    kani::assume(raw <= 0);
    let mode = any_mode();
    let fx = Fx64::<62>::from_raw(raw);
    let dec = Dec64::<18>::from_raw(raw);
    assert!(fx.checked_ln(mode).is_none());
    assert!(fx.checked_log2(mode).is_none());
    assert!(fx.checked_log10(mode).is_none());
    assert!(dec.checked_ln(mode).is_none());
    assert!(dec.checked_log2(mode).is_none());
    assert!(dec.checked_log10(mode).is_none());
}

/// The kernel of the 64-bit logarithms never panics, for every positive
/// raw value: no overflow in the two reductions or in the polynomial, no
/// index out of the tables. Its result is below 63, in units of 2^-120.
/// (Its value is established by the tests.)
#[kani::proof]
#[kani::unwind(6)]
fn log64_kernel_total() {
    let a: u64 = kani::any();
    kani::assume(a >= 1 && a <= i64::MAX as u64);
    assert!(log64::log2_int(a).hi < 63 << 56);
}

/// The scaling and the rounding of the 64-bit logarithms never panic, for
/// every kernel result and every offset below 2^127, every normalised
/// constant, every shift the formats use (65 to 129) and every mode. With
/// `log64_kernel_total` this covers the six functions in every format.
#[kani::proof]
fn log64_round_total() {
    let any = || U128 {
        hi: kani::any(),
        lo: kani::any(),
    };
    let (log, off, mant) = (any(), any(), any());
    let shift: u32 = kani::any();
    kani::assume(log.hi < 1 << 63 && off.hi < 1 << 63);
    kani::assume(mant.hi >= 1 << 63);
    kani::assume(shift >= 65 && shift <= 129);
    let _ = log64::log_round(log, off, mant, shift, any_mode());
}

/// The 128-bit integer root on 16-bit radicands: `q` is the floor of the
/// root and `rem` the rest.
#[kani::proof]
#[kani::unwind(66)]
fn wide_isqrt_rem_definition() {
    let n = kani::any::<u16>() as u128;
    let (q, rem) = isqrt_rem_wide(n);
    assert!(q < 256);
    assert!(q * q + rem == n);
    assert!(rem <= 2 * q);
}

/// The same identity on radicands up to 2^125, the largest a square root
/// of the two types forms: eight free bits placed at the top, so that the
/// radicand is shifted and its root comes from the two divisions.
#[kani::proof]
#[kani::unwind(66)]
fn wide_isqrt_rem_high_radicands() {
    let n = (kani::any::<u8>() as u128) << 117;
    let (q, rem) = isqrt_rem_wide(n);
    assert!(q < 1 << 63);
    assert!(q * q + rem == n);
    assert!(rem <= 2 * q);
}

/// The same identity where the high word is small and the shift large:
/// eight free bits in each 64-bit word.
#[kani::proof]
#[kani::unwind(66)]
fn wide_isqrt_rem_two_words() {
    let n = (kani::any::<u8>() as u128) << 64 | kani::any::<u8>() as u128;
    let (q, rem) = isqrt_rem_wide(n);
    assert!(q < 1 << 36);
    assert!(q * q + rem == n);
    assert!(rem <= 2 * q);
}

/// The 128-bit integer root never panics, for every `u128`: no shift
/// count is out of range and no checked sum overflows. The operations
/// whose bound rests on a quotient are in wrapping form.
#[kani::proof]
#[kani::unwind(66)]
fn wide_isqrt_rem_total() {
    let n: u128 = kani::any();
    let (q, _) = isqrt_rem_wide(n);
    assert!(q <= u64::MAX as u128);
}

/// The root of a half word, for every `u32` from `2^30`: `q` is the floor
/// of the root and `rem` the rest.
#[kani::proof]
#[kani::unwind(18)]
fn wide_isqrt_rem_half_definition() {
    let n: u32 = kani::any();
    kani::assume(n >= 1 << 30);
    let (q, rem) = isqrt_rem_half(n);
    assert!(q >= 1 << 15 && q < 1 << 16);
    assert!(q * q + rem == n);
    assert!(rem <= 2 * q);
}

/// The root of a word from the root of its high half never panics, for
/// every `u64` from `2^62`: no sum overflows, no difference goes below
/// zero.
#[kani::proof]
#[kani::unwind(18)]
fn wide_isqrt_rem_word_total() {
    let n: u64 = kani::any();
    kani::assume(n >= 1 << 62);
    let (s, _) = isqrt_rem_word(n);
    assert!(s < 1 << 32);
}

/// The root of two words from the root of the high word never panics,
/// for every `u128` from `2^126`.
#[kani::proof]
#[kani::unwind(18)]
fn wide_isqrt_normalized_total() {
    let n: u128 = kani::any();
    kani::assume(n >= 1 << 126);
    let _ = isqrt_normalized(n);
}

/// The rounding of a quotient given by its magnitudes, on 8-bit quotients
/// and 4-bit divisors: the result is the rounding each mode defines.
#[kani::proof]
fn wide_round_magnitude_definition() {
    let (q, r, d) = (
        kani::any::<u8>() as u128,
        kani::any::<u8>() as u128,
        kani::any::<u8>() as u128,
    );
    kani::assume(r < d && d < 16);
    let negative: bool = kani::any();
    let mode = any_mode();
    let got = round_magnitude_wide(q, r, d, negative, mode);
    let n = (q * d + r) as i128;
    let n = if negative { -n } else { n };
    assert!(is_rounded_wide(n, d as i128, mode, got));
}

/// The same rounding never panics on its whole domain, quotients below
/// 2^126 and every remainder below every divisor: the result is the
/// quotient or the next integer in magnitude, with the sign.
#[kani::proof]
fn wide_round_magnitude_total() {
    let (q, r, d): (u128, u128, u128) = (kani::any(), kani::any(), kani::any());
    kani::assume(q < 1 << 126 && r < d);
    let negative: bool = kani::any();
    let got = round_magnitude_wide(q, r, d, negative, any_mode());
    let mag = got.unsigned_abs();
    assert!(mag == q || mag == q + 1);
    assert!(got == 0 || (got < 0) == negative);
    assert!(r != 0 || mag == q);
}

/// Is `r` the root of `n` rounded per `mode`? By squaring.
fn is_rounded_root(n: i128, mode: Rounding, r: i128) -> bool {
    match mode {
        Rounding::Floor | Rounding::Trunc => r * r <= n && n < (r + 1) * (r + 1),
        Rounding::Ceil => n <= r * r && (r == 0 || (r - 1) * (r - 1) < n),
        _ => 4 * n < (2 * r + 1) * (2 * r + 1) && (r == 0 || (2 * r - 1) * (2 * r - 1) < 4 * n),
    }
}

/// The square root of `Fx64<8>` and of `Dec64<2>` on 12-bit raw values:
/// `None` exactly for a negative value, otherwise the correctly rounded
/// root in every mode, by squaring.
#[kani::proof]
#[kani::unwind(66)]
fn wide_sqrt_correctly_rounded() {
    let raw = (kani::any::<i16>() >> 4) as i64;
    let mode = any_mode();
    let fx = Fx64::<8>::from_raw(raw).checked_sqrt(mode);
    let dec = Dec64::<2>::from_raw(raw).checked_sqrt(mode);
    if raw < 0 {
        assert!(fx.is_none() && dec.is_none());
        return;
    }
    let (Some(fx), Some(dec)) = (fx, dec) else {
        unreachable!()
    };
    assert!(fx.raw() >= 0 && dec.raw() >= 0);
    assert!(is_rounded_root((raw as i128) << 8, mode, fx.raw() as i128));
    assert!(is_rounded_root(raw as i128 * 100, mode, dec.raw() as i128));
}

/// The square root never panics and always has a result for a value that
/// is not negative, in the widest formats: for every `i64` in `Fx64<62>`,
/// and in `Dec64<18>` for `k * 2^48` with every 16-bit `k`, which reaches
/// both ends of the range. (A free 64-bit value times `10^18` did not finish in
/// the time a CI job allows.)
#[kani::proof]
#[kani::unwind(66)]
fn wide_sqrt_total() {
    let raw: i64 = kani::any();
    let mode = any_mode();
    match Fx64::<62>::from_raw(raw).checked_sqrt(mode) {
        Some(r) => assert!(raw >= 0 && r.raw() >= 0),
        None => assert!(raw < 0),
    }
    let top = (kani::any::<i16>() as i64) << 48;
    match Dec64::<18>::from_raw(top).checked_sqrt(mode) {
        Some(r) => assert!(top >= 0 && r.raw() >= 0),
        None => assert!(top < 0),
    }
}

/// The reciprocal of `Fx64<3>` and of `Dec64<1>` on 8-bit raw values:
/// `None` exactly for zero, otherwise the rounding each mode defines of
/// `64 / raw` and of `100 / raw`.
#[kani::proof]
fn wide_recip_small() {
    let raw = kani::any::<i8>() as i64;
    let mode = any_mode();
    let fx = Fx64::<3>::from_raw(raw).checked_recip(mode);
    let dec = Dec64::<1>::from_raw(raw).checked_recip(mode);
    if raw == 0 {
        assert!(fx.is_none() && dec.is_none());
        return;
    }
    let (Some(fx), Some(dec)) = (fx, dec) else {
        unreachable!()
    };
    // The same rational over a positive divisor.
    let s = if raw < 0 { -1 } else { 1 };
    let d = s * raw as i128;
    assert!(is_rounded_wide(s * 64, d, mode, fx.raw() as i128));
    assert!(is_rounded_wide(s * 100, d, mode, dec.raw() as i128));
}

/// The hypotenuse of two 8-bit raw values is correctly rounded in every
/// mode, by squaring, and identical in the two types.
#[kani::proof]
#[kani::unwind(66)]
fn wide_hypot_correctly_rounded_8() {
    let (a, b) = (kani::any::<i8>() as i64, kani::any::<i8>() as i64);
    let mode = any_mode();
    let Some(r) = Fx64::<32>::from_raw(a).checked_hypot(Fx64::from_raw(b), mode) else {
        unreachable!()
    };
    let Some(d) = Dec64::<4>::from_raw(a).checked_hypot(Dec64::from_raw(b), mode) else {
        unreachable!()
    };
    assert!(r.raw() == d.raw() && r.raw() >= 0);
    let n = (a as i128) * (a as i128) + (b as i128) * (b as i128);
    assert!(is_rounded_root(n, mode, r.raw() as i128));
}

/// The hypotenuse never panics at the top of the range: one leg is
/// `k * 2^56` for every 8-bit `k` (so it reaches `i64::MIN`), the other is
/// one of the extremes and small values, in both types. The sum of squares
/// cannot overflow; a result is not below the first leg; the most negative
/// value never has a result. A fully free 64-bit leg is beyond the solver
/// (its square feeds the 64 steps of the root); the tests cover it.
#[kani::proof]
#[kani::unwind(66)]
fn wide_hypot_total() {
    let a = (kani::any::<i8>() as i64) << 56;
    let b = match kani::any::<u8>() % 6 {
        0 => 0,
        1 => 1,
        2 => -1,
        3 => i64::MAX,
        4 => i64::MIN,
        _ => 1 << 32,
    };
    let mode = any_mode();
    let fx = Fx64::<32>::from_raw(a).checked_hypot(Fx64::from_raw(b), mode);
    let dec = Dec64::<4>::from_raw(b).checked_hypot(Dec64::from_raw(a), mode);
    if a == i64::MIN || b == i64::MIN {
        assert!(fx.is_none() && dec.is_none());
    }
    if let Some(r) = fx {
        assert!(r.raw() as i128 >= (a as i128).abs());
    }
    if let Some(r) = dec {
        assert!(r.raw() as i128 >= (a as i128).abs());
    }
    if b == 0 && a != i64::MIN {
        assert!(fx.is_some() && dec.is_some());
    }
}

/// The product of two formats into a third on 8-bit raw values: eighths by
/// quarters into halves (`a * b / 16`) and hundredths by tenths into tenths
/// (`a * b / 100`) are the rounding each mode defines; into more bits or
/// digits than the product has, the product is exact; the saturating form
/// has the same value.
#[kani::proof]
fn wide_mul_to_small() {
    let (a, b): (i8, i8) = (kani::any(), kani::any());
    let prod = a as i128 * b as i128;
    let mode = any_mode();
    let (x, y) = (Fx64::<3>::from_raw(a as i64), Fx64::<2>::from_raw(b as i64));
    let Some(p) = x.checked_mul_to::<2, 1>(y, mode) else {
        unreachable!()
    };
    assert!(is_rounded_wide(prod, 16, mode, p.raw() as i128));
    assert!(x.saturating_mul_to::<2, 1>(y, mode).raw() == p.raw());
    let Some(p) = x.checked_mul_to::<2, 7>(y, mode) else {
        unreachable!()
    };
    assert!(p.raw() as i128 == prod * 4);
    let (u, v) = (
        Dec64::<2>::from_raw(a as i64),
        Dec64::<1>::from_raw(b as i64),
    );
    let Some(p) = u.checked_mul_to::<1, 1>(v, mode) else {
        unreachable!()
    };
    assert!(is_rounded_wide(prod, 100, mode, p.raw() as i128));
    assert!(u.saturating_mul_to::<1, 1>(v, mode).raw() == p.raw());
    let Some(p) = u.checked_mul_to::<1, 5>(v, mode) else {
        unreachable!()
    };
    assert!(p.raw() as i128 == prod * 100);
}

/// The product of two `Fx64` into a third format, for every pair of `i64`,
/// scaled down by the widest shift and scaled up: no panic, and the two
/// forms agree: the checked value is the saturating one, and where it is
/// `None` the saturating one is the end of the range on the side of the
/// sign. (That `None` occurs exactly out of range is tested, not proved.)
#[kani::proof]
fn fx64_mul_to_total() {
    let (a, b): (i64, i64) = (kani::any(), kani::any());
    let mode = any_mode();
    let end = if (a < 0) == (b < 0) {
        i64::MAX
    } else {
        i64::MIN
    };
    let (x, y) = (Fx64::<62>::from_raw(a), Fx64::<62>::from_raw(b));
    let clamped = x.saturating_mul_to::<62, 0>(y, mode).raw();
    match x.checked_mul_to::<62, 0>(y, mode) {
        Some(v) => assert!(v.raw() == clamped),
        None => assert!(clamped == end),
    }
    let (x, y) = (Fx64::<20>::from_raw(a), Fx64::<10>::from_raw(b));
    let clamped = x.saturating_mul_to::<10, 62>(y, mode).raw();
    match x.checked_mul_to::<10, 62>(y, mode) {
        Some(v) => assert!(v.raw() == clamped),
        None => assert!(clamped == end),
    }
}

/// A decimal product whose step exceeds 10^18, in two divisions: a
/// multiple of 10^17 below 90 * 10^17 by an 8-bit value, both with eighteen
/// digits, into seventeen. The step is 10^19, so the result is the rounding
/// each mode defines of `k * b / 100`.
#[kani::proof]
fn dec64_mul_to_two_divisions_small() {
    let (k, b): (i8, i8) = (kani::any(), kani::any());
    kani::assume(-90 <= k && k <= 90);
    let mode = any_mode();
    let x = Dec64::<18>::from_raw(k as i64 * 100_000_000_000_000_000);
    let y = Dec64::<18>::from_raw(b as i64);
    let Some(p) = x.checked_mul_to::<18, 17>(y, mode) else {
        unreachable!()
    };
    assert!(is_rounded_wide(
        k as i128 * b as i128,
        100,
        mode,
        p.raw() as i128
    ));
    assert!(x.saturating_mul_to::<18, 17>(y, mode).raw() == p.raw());
}

/// The quotient of two formats into a third, on every 8-bit dividend and
/// every divisor from -8 to 7, scaled up
/// and scaled down: eighths by quarters into halves (`a / b`) and into
/// sixteenths (`8 a / b`), eighths by integers into halves (`a / (4 b)`);
/// hundredths by tenths into tenths (`a / b`) and into thousandths
/// (`100 a / b`), hundredths by integers into tenths (`a / (10 b)`). Each is
/// the rounding its mode defines, and `None` exactly for a zero divisor.
#[kani::proof]
fn wide_div_to_small() {
    let (a, b): (i8, i8) = (kani::any(), kani::any::<i8>() >> 4);
    let mode = any_mode();
    let (x, y) = (Fx64::<3>::from_raw(a as i64), Fx64::<2>::from_raw(b as i64));
    let (u, v) = (
        Dec64::<2>::from_raw(a as i64),
        Dec64::<1>::from_raw(b as i64),
    );
    let int = (
        Fx64::<0>::from_raw(b as i64),
        Dec64::<0>::from_raw(b as i64),
    );
    let quotients = [
        (x.checked_div_to::<2, 1>(y, mode).map(Fx64::raw), 1, 1),
        (x.checked_div_to::<2, 4>(y, mode).map(Fx64::raw), 8, 1),
        (x.checked_div_to::<0, 1>(int.0, mode).map(Fx64::raw), 1, 4),
        (u.checked_div_to::<1, 1>(v, mode).map(Dec64::raw), 1, 1),
        (u.checked_div_to::<1, 3>(v, mode).map(Dec64::raw), 100, 1),
        (u.checked_div_to::<0, 1>(int.1, mode).map(Dec64::raw), 1, 10),
    ];
    // The same rational over a positive divisor.
    let s = if b < 0 { -1 } else { 1 };
    for (got, up, down) in quotients {
        match got {
            Some(q) => {
                assert!(b != 0);
                assert!(is_rounded_wide(
                    s * a as i128 * up,
                    s * b as i128 * down,
                    mode,
                    q as i128
                ));
            }
            None => assert!(b == 0),
        }
    }
    assert!(
        x.saturating_div_to::<0, 1>(int.0, mode).map(Fx64::raw)
            == x.checked_div_to::<0, 1>(int.0, mode).map(Fx64::raw)
    );
    assert!(
        u.saturating_div_to::<1, 3>(v, mode).map(Dec64::raw)
            == u.checked_div_to::<1, 3>(v, mode).map(Dec64::raw)
    );
}

/// A quotient scaled up by the widest factor, by the value one, for every
/// `i64` dividend: an integer by `Fx64<62>` into `Fx64<62>` is `a * 2^62`,
/// so it has a result for -2 to 1 only, and the saturating form is the end
/// of the range on the side of the sign elsewhere. This is the path where
/// the numerator leaves the 128-bit working.
#[kani::proof]
fn fx64_div_to_range() {
    let a: i64 = kani::any();
    let mode = any_mode();
    let (x, one) = (Fx64::<0>::from_raw(a), Fx64::<62>::ONE);
    let got = x.checked_div_to::<62, 62>(one, mode).map(Fx64::raw);
    let clamped = x.saturating_div_to::<62, 62>(one, mode).map(Fx64::raw);
    if -2 <= a && a <= 1 {
        assert!(got == Some(a << 62) && clamped == got);
    } else {
        assert!(got.is_none());
        assert!(clamped == Some(if a < 0 { i64::MIN } else { i64::MAX }));
    }
}

/// The float conversions (feature `float`; always built under Kani).
mod float {
    use super::any_mode;
    use crate::{Dec32, Fx32, Rounding};

    /// Any `f64`, any mode: no panic. A NaN or an infinity is refused, and
    /// so is a magnitude of 128 or more, the end of the Q8.24 range.
    #[kani::proof]
    fn fx24_from_f64_total() {
        let x = f64::from_bits(kani::any());
        let got = Fx32::<24>::checked_from_f64(x, any_mode());
        if !x.is_finite() || x >= 128.0 || x < -129.0 {
            assert!(got.is_none());
        }
        if x.is_finite() && x > -128.0 && x < 127.0 {
            assert!(got.is_some());
        }
    }

    /// Any `f32`, any mode: no panic, and the same refusals.
    #[kani::proof]
    fn fx24_from_f32_total() {
        let x = f32::from_bits(kani::any());
        let got = Fx32::<24>::checked_from_f32(x, any_mode());
        if !x.is_finite() || x >= 128.0 || x < -129.0 {
            assert!(got.is_none());
        }
        if x.is_finite() && x > -128.0 && x < 127.0 {
            assert!(got.is_some());
        }
    }

    /// Any value of `Fx32<24>` survives the trip through an `f64`, in any
    /// mode: the conversion to the float is exact.
    #[kani::proof]
    fn fx24_f64_round_trip() {
        let x = Fx32::<24>::from_raw(kani::any());
        assert!(Fx32::<24>::checked_from_f64(x.to_f64(), any_mode()) == Some(x));
    }

    /// The `f32` of an integer is the one the processor's conversion gives,
    /// which rounds to nearest, ties to even; the directed modes bracket it.
    #[kani::proof]
    fn fx0_to_f32_is_the_cast() {
        let raw: i32 = kani::any();
        let x = Fx32::<0>::from_raw(raw);
        assert!(x.to_f32(Rounding::NearestTiesEven).to_bits() == (raw as f32).to_bits());
        assert!(x.to_f32(Rounding::Floor) <= raw as f32);
        assert!(x.to_f32(Rounding::Ceil) >= raw as f32);
        assert!(x.to_f64().to_bits() == (raw as f64).to_bits());
    }

    /// Any `f64`, any mode, to `Dec32<2>`: no panic, and the refusals.
    #[kani::proof]
    fn dec2_from_f64_total() {
        let x = f64::from_bits(kani::any());
        let got = Dec32::<2>::checked_from_f64(x, any_mode());
        if !x.is_finite() || x >= 21_474_837.0 || x <= -21_474_838.0 {
            assert!(got.is_none());
        }
        if x.is_finite() && x > -21_474_836.0 && x < 21_474_836.0 {
            assert!(got.is_some());
        }
    }

    /// The value of a conversion from an `f64`, for the floats within the
    /// range: scaling by `2^24` is exact in an `f64`, and the result is the
    /// integer that the mode selects around it.
    #[kani::proof]
    fn fx24_from_f64_value() {
        let x = f64::from_bits(kani::any());
        kani::assume(x.is_finite() && x > -128.0 && x < 127.0);
        let scaled = x * 16_777_216.0;
        let at = |mode| match Fx32::<24>::checked_from_f64(x, mode) {
            Some(v) => v.raw() as f64,
            None => f64::NAN,
        };
        let (lo, hi) = (at(Rounding::Floor), at(Rounding::Ceil));
        assert!(lo <= scaled && scaled < lo + 1.0);
        assert!(hi >= scaled && scaled > hi - 1.0);
        let near = at(any_mode());
        assert!(near == lo || near == hi);
    }

    /// `Dec32<2>` to a float, on 16-bit values: no panic, a finite result of
    /// the sign of the value, and every mode between `Floor` and `Ceil`. The
    /// 128-bit division by the scale is beyond the solver on all of `i32`.
    #[kani::proof]
    fn dec2_to_f64_small() {
        let raw: i16 = kani::any();
        let x = Dec32::<2>::from_raw(raw as i32);
        let (lo, hi) = (x.to_f64(Rounding::Floor), x.to_f64(Rounding::Ceil));
        assert!(lo.is_finite() && hi.is_finite() && lo <= hi);
        assert!((raw < 0) == (hi < 0.0) && (raw > 0) == (lo > 0.0));
        let near = x.to_f64(any_mode());
        assert!(lo <= near && near <= hi);
    }
}

/// The `serde` feature, through the minimal format of
/// `tests/common/wire.rs`.
#[cfg(feature = "serde")]
mod serde_proofs {
    use crate::serde::wire::{Wire, from_wire_quiet, to_wire_quiet};
    use crate::{Dec32, Dec64, Fx32, Fx64};

    /// The raw-integer form of the 32-bit types, every raw value: a binary
    /// value in both kinds of format, a decimal value in a format that is
    /// not human-readable. The format receives the raw integer as an `i32`
    /// and the value read back is the same; an `i64` is accepted exactly
    /// when it fits an `i32`, and is then that value.
    #[kani::proof]
    fn serde_raw_round_trip() {
        let (raw, human): (i32, bool) = kani::any();
        let wire = Wire::I32(raw);
        let x = Fx32::<16>::from_raw(raw);
        assert!(to_wire_quiet(&x, human) == Ok(wire));
        assert!(from_wire_quiet(&wire, human) == Ok(x));
        let x = Dec32::<2>::from_raw(raw);
        assert!(to_wire_quiet(&x, false) == Ok(wire));
        assert!(from_wire_quiet(&wire, false) == Ok(x));
        // The decimal type does not read an integer where text is expected.
        assert!(from_wire_quiet::<Dec32<2>>(&wire, true).is_err());

        let wide: i64 = kani::any();
        let wire = Wire::I64(wide);
        let fits = i32::MIN as i64 <= wide && wide <= i32::MAX as i64;
        match from_wire_quiet::<Fx32<16>>(&wire, human) {
            Ok(x) => assert!(fits && x.raw() as i64 == wide),
            Err(_) => assert!(!fits),
        }
        match from_wire_quiet::<Dec32<2>>(&wire, false) {
            Ok(x) => assert!(fits && x.raw() as i64 == wide),
            Err(_) => assert!(!fits),
        }
    }

    /// The same for the 64-bit types, every raw value: the format receives
    /// an `i64`, the value read back is the same, and an `i32` is read as
    /// the same integer.
    #[kani::proof]
    fn serde_raw_round_trip_wide() {
        let (raw, human): (i64, bool) = kani::any();
        let wire = Wire::I64(raw);
        let x = Fx64::<32>::from_raw(raw);
        assert!(to_wire_quiet(&x, human) == Ok(wire));
        assert!(from_wire_quiet(&wire, human) == Ok(x));
        let x = Dec64::<4>::from_raw(raw);
        assert!(to_wire_quiet(&x, false) == Ok(wire));
        assert!(from_wire_quiet(&wire, false) == Ok(x));
        assert!(from_wire_quiet::<Dec64<4>>(&wire, true).is_err());

        let narrow: i32 = kani::any();
        let wire = Wire::I32(narrow);
        assert!(from_wire_quiet(&wire, human) == Ok(Fx64::<32>::from_raw(narrow as i64)));
        assert!(from_wire_quiet(&wire, false) == Ok(Dec64::<4>::from_raw(narrow as i64)));
    }
}
/// The reduction of the 64-bit sine and cosine never panics, for every
/// 64-bit argument and every 192-bit constant: the rest is at most one
/// half.
#[kani::proof]
fn trig64_reduce_total() {
    let c: [u64; 3] = kani::any();
    let (_, _, g) = trig64::reduce(kani::any(), c);
    assert!(g.hi <= 1 << 63);
    assert!(g.hi < 1 << 63 || g.lo == 0);
}

/// The two series of the 64-bit sine and cosine never underflow, for a
/// squared argument of 8 significant bits at the top of the range (up to
/// one) or at its bottom: each stays within its leading coefficient, so the
/// cosine is at most one. The other arguments are tested only: 128
/// symbolic bits through eight two-limb products are beyond the solver.
#[kani::proof]
#[kani::unwind(10)]
fn trig64_series_total() {
    let k: u8 = kani::any();
    let z = if kani::any() {
        U128 {
            hi: (k as u64) << 56,
            lo: 0,
        }
    } else {
        U128 {
            hi: 0,
            lo: k as u64,
        }
    };
    let cos = trig64::series(z, &trig64::COS_HEAD, &trig64::COS_TAIL, trig64::COS_SHIFT);
    assert!(cos.hi <= 1 << 62);
    assert!(cos.hi < 1 << 62 || cos.lo == 0);
    let sin = trig64::series(z, &trig64::SIN_HEAD, &trig64::SIN_TAIL, trig64::SIN_SHIFT);
    assert!(sin.hi <= 0x6487ed5110b4611a);
}

/// At zero the 64-bit sine is zero and the cosine one, in every format and
/// every mode.
#[kani::proof]
fn trig64_zero() {
    let f: u32 = kani::any();
    kani::assume(f <= 62);
    let d: u32 = kani::any();
    kani::assume(d <= 18);
    let mode = any_mode();
    assert!(trig64::fx_sin_cos(0, f, false, mode) == 0);
    assert!(trig64::fx_sin_cos(0, f, true, mode) == 1 << f);
    assert!(trig64::dec_sin_cos(0, d, false, mode) == 0);
    assert!(Some(trig64::dec_sin_cos(0, d, true, mode)) == 10i64.checked_pow(d));
    assert!(Dec64::<2>::ZERO.cos(mode).raw() == 100);
    assert!(Fx64::<32>::ZERO.cos(mode).raw() == 1 << 32);
    assert!(Dec64::<2>::ZERO.sin(mode).raw() == 0);
    assert!(Fx64::<32>::ZERO.sin(mode).raw() == 0);
}

/// The 64-bit sine and cosine never panic and stay within one, for every
/// 8-bit raw argument at the scale one, in binary and in decimal.
#[kani::proof]
#[kani::unwind(10)]
fn trig64_small_total() {
    let raw = kani::any::<i8>() as i64;
    let mode = any_mode();
    let cosine: bool = kani::any();
    let r = if kani::any() {
        trig64::fx_sin_cos(raw, 0, cosine, mode)
    } else {
        trig64::dec_sin_cos(raw, 0, cosine, mode)
    };
    assert!(r >= -1 && r <= 1);
}

/// The reduction of a 64-bit binary angle in turns never panics and is
/// exact: for every magnitude and every `F`, the rest is at most one half,
/// and it is zero exactly when the angle is a whole number of quarter
/// turns.
#[kani::proof]
fn turns64_fx_reduce_total() {
    let a: u64 = kani::any();
    let f: u32 = kani::any();
    kani::assume(f <= 62);
    let (_, _, g) = trig64::fx_quarters(a, f);
    assert!(g.hi < 1 << 63 || (g.hi == 1 << 63 && g.lo == 0));
    let whole = ((a as u128) << 2) & ((1 << f) - 1) == 0;
    assert!(g.is_zero() == whole);
}

/// A whole number of quarter turns gives 0, 1 or -1 exactly on 64 bits,
/// in every mode: every binary format with a quarter, and `Dec64<2>`, for
/// every count of quarters that fits.
#[kani::proof]
fn turns64_quarters_exact() {
    let k = kani::any::<i8>() as i64;
    let cosine: bool = kani::any();
    let mode = any_mode();
    // sin, cos, -sin, -cos of zero.
    let unit = match (k + cosine as i64).rem_euclid(4) {
        1 => 1,
        3 => -1,
        _ => 0,
    };
    let f: u32 = kani::any();
    kani::assume(f >= 2 && f <= 62);
    if let Some(raw) = k.checked_mul(1 << (f - 2)) {
        assert!(trig64::fx_sin_cos_turns(raw, f, cosine, mode) == unit << f);
    }
    assert!(trig64::dec_sin_cos_turns(25 * k, 2, cosine, mode) == 100 * unit);
}

/// The 64-bit sine and cosine of an angle in turns never panic and stay
/// within one, for every 8-bit raw argument with three fraction bits
/// (eighths of a turn) and with one decimal (tenths), in every mode.
#[kani::proof]
#[kani::unwind(10)]
fn turns64_small_total() {
    let raw = kani::any::<i8>() as i64;
    let mode = any_mode();
    let cosine: bool = kani::any();
    if kani::any() {
        let r = trig64::fx_sin_cos_turns(raw, 3, cosine, mode);
        assert!(r >= -8 && r <= 8);
    } else {
        let r = trig64::dec_sin_cos_turns(raw, 1, cosine, mode);
        assert!(r >= -10 && r <= 10);
    }
}

/// The fixed cases of the 64-bit arctangent, in the working formats and
/// every mode: `None` at the origin, and zero for every point of the
/// positive `x` axis.
#[kani::proof]
fn atan64_fixed_cases() {
    let mode = any_mode();
    let x: i64 = kani::any();
    kani::assume(x > 0);
    let zero = Fx64::<32>::ZERO;
    assert!(zero.checked_atan2(zero, mode).is_none());
    assert!(zero.checked_atan2(Fx64::from_raw(x), mode) == Some(zero));
    let zero = Dec64::<2>::ZERO;
    assert!(zero.checked_atan2(zero, mode).is_none());
    assert!(zero.checked_atan2(Dec64::from_raw(x), mode) == Some(zero));
}

/// The arctangent of the first octant never panics, for a quotient of 8
/// significant bits at the top of the range (every table index, both signs
/// of the rest) or at its bottom: the angle is at most `pi / 4`, rounded.
/// The other quotients are tested only: 128 symbolic bits through fourteen
/// two-limb products are beyond the solver.
#[kani::proof]
#[kani::unwind(7)]
fn atan64_first_octant_total() {
    let k: u8 = kani::any();
    let t = if kani::any() {
        U128 {
            hi: (k as u64) << 56,
            lo: 0,
        }
    } else {
        U128 {
            hi: 0,
            lo: k as u64,
        }
    };
    let a = atan64::first_octant(t);
    assert!(a.hi <= 0xc90fdaa22168c234);
}

/// The kernel of the 64-bit arctangent never panics, for every pair of
/// 4-bit coordinates in every octant, at the scales of the working
/// formats: the interval is ordered and stays within `pi`.
#[kani::proof]
#[kani::unwind(7)]
fn atan64_interval_small() {
    let hi: u64 = kani::any();
    let lo: u64 = kani::any();
    kani::assume(hi >= 1 && hi <= 15 && lo <= hi);
    // A step is 2^62 units, so the high word of pi steps is pi / 4 times
    // the scale: 3373259426.2 for 2^32 and 78.5 for 100.
    let (scale, top) = if kani::any() {
        (1u64 << 32, 3_373_259_427)
    } else {
        (100, 79)
    };
    let Some(by) = Reciprocal::of(hi) else {
        return;
    };
    let (low, best, high) = atan64::interval(lo, hi, kani::any(), kani::any(), scale, by);
    assert!(!best.lt(low) && !high.lt(low));
    assert!(high.hi < top);
}

/// The fixed cases of the 64-bit arctangent in turns, in the working
/// formats and every mode: `None` at the origin, and on the eight
/// directions the whole number of eighths of a turn, for every magnitude.
#[kani::proof]
fn atan64_turns_fixed_cases() {
    let mode = any_mode();
    let a: i64 = kani::any();
    kani::assume(a > 0);
    // One direction, by its count of eighths of a turn.
    let k: i64 = kani::any();
    kani::assume(k >= -3 && k <= 4);
    let (y, x) = match k {
        0 => (0, a),
        1 => (a, a),
        2 => (a, 0),
        3 => (a, -a),
        4 => (0, -a),
        -3 => (-a, -a),
        -2 => (-a, 0),
        _ => (-a, a),
    };
    if kani::any() {
        let r = Fx64::<32>::from_raw(y).checked_atan2_turns(Fx64::from_raw(x), mode);
        assert!(r.map(|v| v.raw()) == Some(k << 29));
        assert!(
            Fx64::<32>::ZERO
                .checked_atan2_turns(Fx64::ZERO, mode)
                .is_none()
        );
    } else {
        // 12.5 steps to the eighth: either neighbour for an odd count.
        let r = Dec64::<2>::from_raw(y).checked_atan2_turns(Dec64::from_raw(x), mode);
        assert!(matches!(r, Some(v) if 2 * v.raw() >= 25 * k - 1 && 2 * v.raw() <= 25 * k + 1));
        assert!(k % 2 != 0 || r.map(|v| 2 * v.raw()) == Some(25 * k));
        assert!(
            Dec64::<2>::ZERO
                .checked_atan2_turns(Dec64::ZERO, mode)
                .is_none()
        );
    }
}

/// The kernel of the 64-bit arctangent in turns never panics, for every
/// pair of 4-bit coordinates in every octant, at the scales of the
/// working formats: the interval is ordered, stays within half a turn and
/// inside the octant of the point.
#[kani::proof]
#[kani::unwind(7)]
fn atan64_turns_interval_small() {
    let hi: u64 = kani::any();
    let lo: u64 = kani::any();
    kani::assume(hi >= 1 && hi <= 15 && lo <= hi);
    // A step is 2^62 units, so the high word of half a turn is an eighth
    // of the scale: 2^29 for 2^32 and 12.5 for 100.
    let (scale, top) = if kani::any() {
        (1u64 << 32, (1 << 29) + 1)
    } else {
        (100, 13)
    };
    let Some(by) = Reciprocal::of(hi) else {
        return;
    };
    let (swap, flip): (bool, bool) = (kani::any(), kani::any());
    let (low, best, high) = atan64::interval_turns(lo, hi, swap, flip, scale, by);
    assert!(!best.lt(low) && !high.lt(best));
    assert!(high.hi < top);
    // The interval is inside the octant: k / 8 to (k + 1) / 8 of a turn.
    let k = match (flip, swap) {
        (false, false) => 0,
        (false, true) => 1,
        (true, true) => 2,
        (true, false) => 3,
    };
    assert!(!low.lt(U128::mul(scale, k).shl(59)) && !U128::mul(scale, k + 1).shl(59).lt(high));
}

fn any_linear64<const D: u32>() -> crate::Linear64<D> {
    let (factor, offset): (i64, i64) = (kani::any(), kani::any());
    kani::assume(factor != 0);
    match crate::Linear64::new(Dec64::from_raw(factor), Dec64::from_raw(offset)) {
        Some(coding) => coding,
        None => unreachable!(),
    }
}

/// Decoding a 64-bit signal, every raw integer with every coding: no
/// panic. With a 32-bit raw integer and a 16-bit factor: `Some` exactly
/// when `raw * factor + offset` fits, and then that value.
#[kani::proof]
fn signal64_decode_exact() {
    let _ = any_linear64::<2>().checked_decode(kani::any());
    let (raw, factor, offset): (i32, i16, i64) = (kani::any(), kani::any(), kani::any());
    if let Some(coding) =
        crate::Linear64::<2>::new(Dec64::from_raw(factor as i64), Dec64::from_raw(offset))
    {
        let exact = (raw as i128) * (factor as i128) + offset as i128;
        match coding.checked_decode(raw as i64) {
            Some(v) => assert!(v.raw() as i128 == exact),
            None => assert!(exact > i64::MAX as i128 || exact < i64::MIN as i128),
        }
    } else {
        assert!(factor == 0);
    }
}

/// Encoding on 64 bits is the rounded division of `value - offset` by the
/// factor, for either sign of the factor, and it fits: every 8-bit value,
/// factor and offset.
#[kani::proof]
fn signal64_encode_8() {
    let (value, factor, offset): (i8, i8, i8) = (kani::any(), kani::any(), kani::any());
    let mode = any_mode();
    let coding = crate::Linear64::<1>::new(
        Dec64::from_raw(factor as i64),
        Dec64::from_raw(offset as i64),
    );
    if let Some(coding) = coding {
        let want = div_round(value as i64 - offset as i64, factor as i64, mode);
        assert!(want.is_some());
        assert!(coding.checked_encode(Dec64::from_raw(value as i64), mode) == want);
    }
}

/// Encoding a decoded value gives the raw integer back, in every mode:
/// every 8-bit raw integer, non-zero factor and offset.
#[kani::proof]
fn signal64_round_trip_8() {
    let (raw, factor, offset): (i8, i8, i8) = (kani::any(), kani::any(), kani::any());
    kani::assume(factor != 0);
    let coding = crate::Linear64::<1>::new(
        Dec64::from_raw(factor as i64),
        Dec64::from_raw(offset as i64),
    );
    if let Some(coding) = coding {
        match coding.checked_decode(raw as i64) {
            Some(v) => assert!(coding.checked_encode(v, any_mode()) == Some(raw as i64)),
            None => unreachable!(),
        }
    }
}

/// A 64-bit signal with any range and any reserved codes, every raw
/// integer. The answer of `decode` is the one of the specification, case
/// by case: the codes first, then the range, then the exact value or
/// `OutOfRange` when it does not fit.
#[kani::proof]
fn signal64_def_total() {
    let def = crate::SignalDef64 {
        coding: any_linear64::<2>(),
        raw_min: kani::any(),
        raw_max: kani::any(),
        not_available: kani::any(),
        error: kani::any(),
    };
    let raw: i64 = kani::any();
    let in_range = def.raw_min <= raw && raw <= def.raw_max;
    let value = def.coding.checked_decode(raw);
    match def.decode(raw) {
        Signal::NotAvailable => assert!(def.not_available == Some(raw)),
        Signal::Error => assert!(def.error == Some(raw) && def.not_available != Some(raw)),
        Signal::Valid(v) => {
            assert!(def.not_available != Some(raw) && def.error != Some(raw));
            assert!(in_range && value == Some(v));
        }
        Signal::OutOfRange => {
            assert!(def.not_available != Some(raw) && def.error != Some(raw));
            assert!(!in_range || value.is_none());
        }
    }
}

/// A 64-bit value is encoded exactly when the rounded raw integer reads
/// back as a value: any range and any reserved codes, every 8-bit value,
/// factor and offset.
#[kani::proof]
fn signal64_def_encode_8() {
    let (value, factor, offset): (i8, i8, i8) = (kani::any(), kani::any(), kani::any());
    let coding = crate::Linear64::<1>::new(
        Dec64::from_raw(factor as i64),
        Dec64::from_raw(offset as i64),
    );
    if let Some(coding) = coding {
        let def = crate::SignalDef64 {
            coding,
            raw_min: kani::any(),
            raw_max: kani::any(),
            not_available: kani::any(),
            error: kani::any(),
        };
        let (x, mode) = (Dec64::from_raw(value as i64), any_mode());
        let Some(sent) = def.coding.checked_encode(x, mode) else {
            unreachable!()
        };
        match def.checked_encode(x, mode) {
            Some(q) => assert!(q == sent && def.decode(q).is_valid()),
            None => assert!(!def.decode(sent).is_valid()),
        }
    }
}

/// The 64-bit low-pass filter, from any state it can be in, for the shifts
/// 0, 1, 31 and 62 (a symbolic shift takes a quarter of an hour): with
/// every sample and the state between two bounds, the output and the next
/// state stay between them. By induction the output never leaves the range
/// of the initial value and of the samples, and the state never leaves 126
/// bits.
#[kani::proof]
fn low_pass64_stays_between_its_inputs() {
    let shift: u32 = match kani::any::<u8>() % 4 {
        0 => 0,
        1 => 1,
        2 => 31,
        _ => 62,
    };
    let (lo, hi, x): (i64, i64, i64) = (kani::any(), kani::any(), kani::any());
    kani::assume(lo <= x && x <= hi);
    let state: i128 = kani::any();
    kani::assume((lo as i128) << shift <= state && state <= (hi as i128) << shift);
    let mut filter = crate::LowPass64::<32>::with_state(state, shift, any_mode());
    let before = filter.value().raw();
    assert!(lo <= before && before <= hi);
    let y = filter.update(Fx64::from_raw(x)).raw();
    assert!(lo <= y && y <= hi);
    assert!((lo as i128) << shift <= filter.state() && filter.state() <= (hi as i128) << shift);
}

/// The 64-bit low-pass filter under a constant input, for the shifts 0, 1,
/// 4 and 62: the distance of the state to the input never grows nor
/// changes side, it shrinks whenever the output is not yet the input, and
/// an output equal to the input stays.
#[kani::proof]
fn low_pass64_approaches_a_constant_input() {
    let shift: u32 = match kani::any::<u8>() % 4 {
        0 => 0,
        1 => 1,
        2 => 4,
        _ => 62,
    };
    let (y0, x): (i64, i64) = (kani::any(), kani::any());
    let (lo, hi) = (if y0 < x { y0 } else { x }, if y0 < x { x } else { y0 });
    let state: i128 = kani::any();
    kani::assume((lo as i128) << shift <= state && state <= (hi as i128) << shift);
    let target = (x as i128) << shift;
    let mut filter = crate::LowPass64::<32>::with_state(state, shift, any_mode());
    let before = filter.value().raw();
    let after = filter.update(Fx64::from_raw(x)).raw();
    let (e0, e1) = (state - target, filter.state() - target);
    if before == x {
        assert!(e1 == e0 && after == x);
    } else if e0 > 0 {
        assert!(0 <= e1 && e1 < e0 && x <= after && after <= before);
    } else {
        assert!(e0 < e1 && e1 <= 0 && before <= after && after <= x);
    }
}

/// Building and resetting the 64-bit low-pass filter, for every shift,
/// value and mode: refused exactly above a shift of 62; the output is the
/// value given, and the state is that value times `2^shift`, the base case
/// of the two proofs above.
#[kani::proof]
fn low_pass64_new_total() {
    let (shift, y0, y1): (u32, i64, i64) = (kani::any(), kani::any(), kani::any());
    let Some(mut filter) = crate::LowPass64::<32>::new(shift, Fx64::from_raw(y0), any_mode())
    else {
        assert!(shift > 62);
        return;
    };
    assert!(shift <= 62);
    assert!(filter.state() == (y0 as i128) << shift && filter.value().raw() == y0);
    filter.reset(Fx64::from_raw(y1));
    assert!(filter.state() == (y1 as i128) << shift && filter.value().raw() == y1);
}

/// The 64-bit moving average over three samples, for five samples: before
/// the window is full it is the mean of what was received, then the mean
/// of the last three, rounded as the mode defines.
#[kani::proof]
#[kani::unwind(6)]
fn moving_average64_window_3() {
    let xs: [i16; 5] = kani::any();
    let far: i64 = if kani::any() { 0 } else { 1 << 40 };
    let mode = any_mode();
    let mut mean = crate::MovingAverage64::<32, 3>::new();
    assert!(mean.value(mode).is_none());
    let mut k = 0;
    while k < 5 {
        mean.update(Fx64::from_raw(xs[k] as i64 + far));
        k += 1;
        let (count, sum) = match k {
            1 => (1i128, xs[0] as i128),
            2 => (2, xs[0] as i128 + xs[1] as i128),
            _ => (3, xs[k - 3] as i128 + xs[k - 2] as i128 + xs[k - 1] as i128),
        };
        assert!(mean.len() as i128 == count);
        let Some(q) = mean.value(mode) else {
            unreachable!()
        };
        assert!(is_rounded_wide(
            sum + count * far as i128,
            count,
            mode,
            q.raw() as i128
        ));
    }
}

/// The 64-bit integrator with limits of any value, for the step one: from
/// any sum it can hold and for any sample, the sum stays within its limits
/// and the value read is the sum, within the limits given.
#[kani::proof]
fn integrator64_within_limits() {
    let (min, max, x): (i64, i64, i64) = (kani::any(), kani::any(), kani::any());
    kani::assume(min <= 0 && 0 <= max);
    let (min, max) = (Fx64::<32>::from_raw(min), Fx64::<32>::from_raw(max));
    let Some(integral) = crate::Integrator64::new(Fx64::<0>::from_raw(1), min, max) else {
        assert!(min.raw() == 0 && max.raw() == 0);
        return;
    };
    let (zero, lo, hi) = integral.sums();
    assert!(zero == 0 && lo == min.raw() as i128 && hi == max.raw() as i128 && lo < hi);
    let sum: i128 = kani::any();
    kani::assume(lo <= sum && sum <= hi);
    let mut integral = integral.with_sum(sum);
    integral.saturating_update(Fx64::from_raw(x));
    let (sum, _, _) = integral.sums();
    assert!(lo <= sum && sum <= hi);
    assert!(integral.value(any_mode()).raw() as i128 == sum);
}

/// The 64-bit integrator on small operands, for the steps 1/1024, 0.75 and
/// 1: 8-bit limits, any sum it can hold and any 8-bit sample. The limits
/// of the sum are the extreme sums inside the limits given, the sum stays
/// within them, and the value read is the product of the sum and of the
/// step, rounded as the mode defines and within the limits given.
#[kani::proof]
fn integrator64_small() {
    let (min, max, x): (i8, i8, i8) = (kani::any(), kani::any(), kani::any());
    kani::assume(min <= 0 && 0 <= max);
    let (min, max) = (
        Fx64::<32>::from_raw(min as i64),
        Fx64::<32>::from_raw(max as i64),
    );
    let (built, step, bits) = match kani::any::<u8>() % 3 {
        0 => (
            crate::Integrator64::new(Fx64::<10>::from_raw(1), min, max),
            1i128,
            10u32,
        ),
        1 => (
            crate::Integrator64::new(Fx64::<2>::from_raw(3), min, max),
            3,
            2,
        ),
        _ => (
            crate::Integrator64::new(Fx64::<0>::from_raw(1), min, max),
            1,
            0,
        ),
    };
    let (low, high) = ((min.raw() as i128) << bits, (max.raw() as i128) << bits);
    // Refused exactly when no whole step fits on either side.
    let room = high >= step || low <= -step;
    let Some(integral) = built else {
        assert!(!room);
        return;
    };
    let (zero, lo, hi) = integral.sums();
    assert!(room && zero == 0 && lo <= 0 && 0 <= hi && lo < hi);
    assert!(lo * step >= low && (lo - 1) * step < low);
    assert!(hi * step <= high && (hi + 1) * step > high);
    let sum: i128 = kani::any();
    kani::assume(lo <= sum && sum <= hi);
    let mut integral = integral.with_sum(sum);
    integral.saturating_update(Fx64::from_raw(x as i64));
    let (sum, _, _) = integral.sums();
    assert!(lo <= sum && sum <= hi);
    let mode = any_mode();
    let y = integral.value(mode).raw();
    assert!(min.raw() <= y && y <= max.raw());
    assert!(is_rounded_wide(sum * step, 1i128 << bits, mode, y as i128));
}

/// What a decimal text written into a buffer must be, for the harnesses
/// below: `Some` exactly when the buffer holds the text; then the sign first
/// for a negative value and nowhere else, the point `digits` bytes from the
/// end and nowhere else, at least one digit before it, and digits
/// everywhere else. `int_digits` is the number of digits of the magnitude.
fn check_decimal_shape(
    text: Option<&[u8]>,
    size: usize,
    negative: bool,
    int_digits: usize,
    digits: usize,
) {
    let len = int_digits.max(digits + 1) + usize::from(digits > 0) + usize::from(negative);
    let Some(text) = text else {
        assert!(size < len);
        return;
    };
    assert!(text.len() == len && len <= size);
    let mut i = 0;
    while i < len {
        let byte = text[i];
        if negative && i == 0 {
            assert!(byte == b'-');
        } else if digits > 0 && i == len - 1 - digits {
            assert!(byte == b'.');
            assert!(i > usize::from(negative));
        } else {
            assert!(byte.is_ascii_digit());
        }
        i += 1;
    }
}

/// Decimal text into a byte buffer, the 32-bit kernel: every magnitude and
/// sign, every number of fractional digits of a `Dec32`, every buffer of up
/// to 13 bytes. No panic; `None` exactly when the buffer is too short; the
/// sign, the point and the digits are where they belong; 12 bytes always
/// suffice.
#[kani::proof]
#[kani::unwind(15)]
fn text_bytes_total() {
    let (negative, mag, digits): (bool, u32, u32) = kani::any();
    kani::assume(digits <= 9);
    let size: usize = kani::any();
    kani::assume(size <= 13);
    let mut buf = [0u8; 13];
    if let Some(buf) = buf.get_mut(..size) {
        let text = write_decimal_32(buf, negative, mag, digits);
        assert!(size < 12 || text.is_some());
        let negative = negative && mag != 0;
        check_decimal_shape(text, size, negative, decimal_len_32(mag), digits as usize);
    }
}

/// The same for the 64-bit kernel, with the fractional digits of a `Dec64`
/// and buffers of up to 22 bytes, for every magnitude of an `i64`: 21 bytes
/// always suffice. (A `u64` above `2^63` has one digit more.)
#[kani::proof]
#[kani::unwind(24)]
fn text_bytes_wide_total() {
    let (negative, mag, digits): (bool, u64, u32) = kani::any();
    kani::assume(mag <= 1 << 63);
    kani::assume(digits <= 18);
    let size: usize = kani::any();
    kani::assume(size <= 22);
    let mut buf = [0u8; 22];
    if let Some(buf) = buf.get_mut(..size) {
        let text = write_decimal_64(buf, negative, mag, digits);
        assert!(size < 21 || text.is_some());
        let negative = negative && mag != 0;
        check_decimal_shape(text, size, negative, decimal_len_64(mag), digits as usize);
    }
}

/// The digits written are those of the value, on 16-bit magnitudes, for
/// both kernels and every number of fractional digits up to 6: read without
/// its point, the text is the magnitude. A solver does not finish this
/// identity on a full word, where each digit is a division.
#[kani::proof]
#[kani::unwind(10)]
fn text_bytes_value() {
    let mag: u16 = kani::any();
    let digits: u32 = kani::any();
    kani::assume(digits <= 6);
    let read = |text: Option<&[u8]>| {
        let Some(text) = text else { unreachable!() };
        let mut value: u32 = 0;
        let mut i = 0;
        while i < text.len() {
            if text[i] != b'.' {
                value = value * 10 + (text[i] - b'0') as u32;
            }
            i += 1;
        }
        value
    };
    let mut buf = [0u8; 8];
    assert!(read(write_decimal_32(&mut buf, false, mag as u32, digits)) == mag as u32);
    let mut buf = [0u8; 8];
    assert!(read(write_decimal_64(&mut buf, false, mag as u64, digits)) == mag as u32);
}

/// The `defmt` feature. A `Format` implementation itself hands its bytes
/// to the logger of the program, which a proof does not have: these
/// harnesses cover the step before it, the text a decimal type logs.
#[cfg(feature = "defmt")]
mod defmt_proofs {
    use super::any_mode;
    use crate::defmt::text;
    use crate::{Dec32, Dec64, Fx32};

    /// The text of every `Dec32<2>`, in the 12-byte buffer of its `Format`
    /// implementation: the buffer is long enough and the bytes are a `str`,
    /// so neither fallback of `text` is taken and the text logged is the one
    /// `checked_text` wrote. The 21-byte buffer of `Dec64` and `FxDisplay`
    /// has no such harness: validating 21 bytes as a `str` did not finish.
    /// `text_bytes_wide_total` proves that 21 bytes suffice and that every
    /// byte written is a digit, the sign or the point.
    #[kani::proof]
    #[kani::unwind(15)]
    fn defmt_text_total() {
        let x = Dec32::<2>::from_raw(kani::any());
        let mut buf = [0u8; 12];
        let mut copy = [0u8; 12];
        let len = match x.checked_text(&mut copy) {
            Some(written) => written.len(),
            None => 0,
        };
        let logged = text(x.checked_text(&mut buf));
        assert!(len >= 4 && logged.len() == len);
        assert!(logged.as_bytes().first() != Some(&b'?'));
    }
}

/// The quotients satisfy what their models allow: every pair of i32
/// operands, every mode, in Fx32<24> (checked and saturating) and Dec32<2>.
#[kani::proof]
fn model_div_conforms() {
    let (a, b): (i32, i32) = (kani::any(), kani::any());
    let mode = any_mode();
    let (x, y) = (Fx32::<24>::from_raw(a), Fx32::<24>::from_raw(b));
    assert!(allows::div(a, b, x.checked_div(y, mode).map(|q| q.raw())));
    assert!(allows::saturating_div(
        a,
        b,
        x.saturating_div(y, mode).map(|q| q.raw())
    ));
    let (x, y) = (Dec32::<2>::from_raw(a), Dec32::<2>::from_raw(b));
    assert!(allows::div(a, b, x.checked_div(y, mode).map(|q| q.raw())));
}

/// The quotients by an integer and the reciprocals satisfy what their
/// models allow: every i32 operand, every mode, in Fx32<24> and Dec32<2>.
#[kani::proof]
fn model_div_int_recip_conform() {
    let (a, k): (i32, i32) = (kani::any(), kani::any());
    let mode = any_mode();
    let (x, y) = (Fx32::<24>::from_raw(a), Dec32::<2>::from_raw(a));
    assert!(allows::div_int(
        a,
        k,
        x.checked_div_int(k, mode).map(|q| q.raw())
    ));
    assert!(allows::div_int(
        a,
        k,
        y.checked_div_int(k, mode).map(|q| q.raw())
    ));
    let r = x.checked_recip(mode).map(|q| q.raw());
    assert!(allows::recip(a, model::fx::recip_is_none(a), r));
    let r = y.checked_recip(mode).map(|q| q.raw());
    assert!(allows::recip(a, model::dec::recip_is_none(a), r));
}

/// The logarithms, the powers and the trigonometric functions satisfy what
/// their models allow, in Fx32<24> and Dec32<2>. The predicates only bind
/// fixed cases, so only these are run: an argument that is not positive for
/// the logarithms; the exponent zero or the base zero for the powers; zero
/// for the sine and the cosine; a zero ordinate for the arctangent.
#[kani::proof]
#[kani::unwind(34)]
fn model_fixed_cases_conform() {
    let mode = any_mode();
    let raw: i32 = kani::any();
    let (fx, dec) = (Fx32::<24>::from_raw(raw), Dec32::<2>::from_raw(raw));
    if raw <= 0 {
        assert!(allows::log(raw, fx.checked_ln(mode).map(|r| r.raw())));
        assert!(allows::log(raw, fx.checked_log2(mode).map(|r| r.raw())));
        assert!(allows::log(raw, fx.checked_log10(mode).map(|r| r.raw())));
        assert!(allows::log(raw, dec.checked_ln(mode).map(|r| r.raw())));
        assert!(allows::log(raw, dec.checked_log2(mode).map(|r| r.raw())));
        assert!(allows::log(raw, dec.checked_log10(mode).map(|r| r.raw())));
    }
    // The exponent zero, every base; the base zero, every exponent.
    assert!(allows::powi(
        raw,
        0,
        1 << 24,
        fx.checked_powi(0, mode).map(|r| r.raw())
    ));
    assert!(allows::powi(
        raw,
        0,
        100,
        dec.checked_powi(0, mode).map(|r| r.raw())
    ));
    let (fz, dz) = (Fx32::<24>::ZERO, Dec32::<2>::ZERO);
    assert!(allows::powi(
        0,
        raw,
        1 << 24,
        fz.checked_powi(raw, mode).map(|r| r.raw())
    ));
    assert!(allows::powi(
        0,
        raw,
        100,
        dz.checked_powi(raw, mode).map(|r| r.raw())
    ));
    assert!(allows::pow(
        0,
        raw,
        1 << 24,
        fz.checked_pow(fx, mode).map(|r| r.raw())
    ));
    assert!(allows::sin(0, fz.sin(mode).raw()) && allows::sin(0, dz.sin(mode).raw()));
    assert!(allows::cos(0, 1 << 24, fz.cos(mode).raw()));
    assert!(allows::cos(0, 100, dz.cos(mode).raw()));
    assert!(allows::atan2(
        0,
        raw,
        fz.checked_atan2(fx, mode).map(|r| r.raw())
    ));
    assert!(allows::atan2(
        0,
        raw,
        dz.checked_atan2(dec, mode).map(|r| r.raw())
    ));
}

/// The binary quotient satisfies what the model of its value allows: the
/// definition of each mode and the two consequences the model states, for
/// every 8-bit raw dividend and every non-zero divisor from -8 to 7 in
/// Fx32<24>. (So the model is not empty. On full operands it rests on what
/// its documentation says.)
#[kani::proof]
fn model_div_exact_conforms_fx() {
    let (a, b) = (kani::any::<i8>() as i32, kani::any::<i8>() as i32);
    kani::assume(b != 0 && -8 <= b && b < 8);
    // -128 / -1 is 128, out of the range of Fx32<24>.
    kani::assume(a != -128);
    let mode = any_mode();
    // 127 * 2^24 / 1 < 2^31: every quotient fits.
    let q = Fx32::<24>::from_raw(a)
        .checked_div(Fx32::from_raw(b), mode)
        .unwrap();
    assert!(allows::div_exact(a, b, 1 << 24, mode, q.raw() as i64));
}

/// The same for the decimal quotient: every 8-bit raw dividend and non-zero
/// divisor in Dec32<2>.
#[kani::proof]
fn model_div_exact_conforms_dec() {
    let (a, b) = (kani::any::<i8>() as i32, kani::any::<i8>() as i32);
    kani::assume(b != 0);
    let mode = any_mode();
    let q = Dec32::<2>::from_raw(a)
        .checked_div(Dec32::from_raw(b), mode)
        .unwrap();
    assert!(allows::div_exact(a, b, 100, mode, q.raw() as i64));
}

/// A caller with the models. A duty cycle, the ratio of a measurement to
/// its full scale, is at most one and never refused when the measurement is
/// within the scale. Without the model the solver does not answer in seven
/// minutes: it has to bound a free 56-bit by 32-bit quotient.
#[kani::proof]
#[kani::stub(Fx32::checked_div, model::fx::checked_div_exact)]
fn model_caller_ratio() {
    let (a, b): (i32, i32) = (kani::any(), kani::any());
    kani::assume(0 <= a && a <= b && b > 0);
    let q = Fx32::<24>::from_raw(a).checked_div(Fx32::from_raw(b), any_mode());
    assert!(matches!(q, Some(q) if 0 <= q.raw() && q.raw() <= 1 << 24));
}

/// A caller that only handles the result: a gain applied when the quotient
/// exists. With the model that states the sign alone, the proof does not
/// read the body of the quotient.
#[kani::proof]
#[kani::stub(Fx32::checked_div, model::fx::checked_div)]
fn model_caller_sign() {
    let (a, b, c): (i32, i32, i32) = (kani::any(), kani::any(), kani::any());
    kani::assume(a > 0 && b > 0 && c > 0);
    let mode = any_mode();
    let x = Fx32::<24>::from_raw(a).checked_div(Fx32::from_raw(b), mode);
    if let Some(y) = x.and_then(|x| x.checked_mul(Fx32::from_raw(c), mode)) {
        assert!(y.raw() >= 0);
    }
}

/// The caller of the story, with no model: a 16-bit raw temperature decoded
/// with the factor 0.25 and the offset -40.00, scaled by a gain between 0.50
/// and 2.00, compared with a limit. The operations themselves are within
/// reach of the solver here (a few seconds).
#[kani::proof]
fn model_caller_signal() {
    let coding = Linear::<2>::new(Dec32::from_raw(25), Dec32::from_raw(-4000)).unwrap();
    let raw: u16 = kani::any();
    let gain: i32 = kani::any();
    kani::assume(50 <= gain && gain <= 200);
    let value = coding.checked_decode(raw as i64).unwrap();
    let scaled = value
        .checked_mul_to::<2, 2>(Dec32::from_raw(gain), any_mode())
        .unwrap();
    // 65535 * 0.25 - 40 = 16343.75, times 2.00; -40.00 times 2.00.
    assert!(-8_000 <= scaled.raw() && scaled.raw() <= 3_268_750);
}

/// The exponent of the 64-bit powers never panics, for every multiplier,
/// every 128-bit mantissa and every shift from 64 to 255, of either sign:
/// the integer part is within 1001 of zero and has the sign of the
/// exponent.
#[kani::proof]
fn pow64_exponent_total() {
    let mant = U128 {
        hi: kani::any(),
        lo: kani::any(),
    };
    let shift: u32 = kani::any();
    kani::assume(shift >= 64 && shift <= 255);
    let neg: bool = kani::any();
    let (k, _) = pow64::exponent(neg, kani::any(), mant, shift);
    assert!(-1001 <= k && k <= 1000);
    assert!(if neg { k < 0 } else { k >= 0 });
}

/// The logarithm behind the 64-bit powers never panics, for every
/// magnitude of a raw value, at the scale of `Fx64<32>`: no index out of
/// the tables, no overflow or borrow in the reductions, the series and the
/// subtraction of the scale. The mantissa is normalised, or zero for the
/// scale itself. (Its value is established by the tests.)
#[kani::proof]
#[kani::unwind(8)]
fn pow64_log_total() {
    let a: u64 = kani::any();
    kani::assume(a >= 1 && a <= 1 << 63);
    let (_, mant, shift) = pow64::log2_ratio(a, pow64::fx_scale(32));
    if a == 1 << 32 {
        assert!(mant.hi == 0 && mant.lo == 0);
    } else {
        assert!(mant.hi >= 1 << 63 && shift >= 121);
    }
}

/// The same at the scale of `Dec64<18>`, the largest decimal one.
#[kani::proof]
#[kani::unwind(8)]
fn pow64_log_total_dec() {
    let a: u64 = kani::any();
    kani::assume(a >= 1 && a <= 1 << 63);
    let Some(scale) = pow64::dec_scale(18) else {
        return;
    };
    let (_, mant, shift) = pow64::log2_ratio(a, scale);
    if a == 1_000_000_000_000_000_000 {
        assert!(mant.hi == 0 && mant.lo == 0);
    } else {
        assert!(mant.hi >= 1 << 63 && shift >= 121);
    }
}

/// The 128-bit power agrees with repeated multiplication, for every 8-bit
/// base, alone or times 2^36, and every exponent up to 5: the value when
/// it is below 2^128, `None` when it is not.
#[kani::proof]
#[kani::unwind(7)]
fn pow64_wide_power_small() {
    let base = (kani::any::<u8>() as u64) << if kani::any() { 36 } else { 0 };
    let e: u64 = kani::any();
    kani::assume(e >= 1 && e <= 5);
    let mut want = Some(1u128);
    let mut i = 0;
    while i < e {
        want = match want {
            Some(w) => w.checked_mul(base as u128),
            None => None,
        };
        i += 1;
    }
    let got = pow64::power_wide(base, e).map(|x| ((x.hi as u128) << 64) | x.lo as u128);
    assert!(got == want);
}

/// The product of a 128-bit value by a word, for limbs and a multiplier
/// that are an 8-bit value at the bottom or at the top of 64 bits: the
/// product when it is below 2^128, `None` when it is not. (A symbolic
/// product of full limbs did not finish.)
#[kani::proof]
fn pow64_times_small_limbs() {
    let limb = || (kani::any::<u8>() as u64) << if kani::any() { 56 } else { 0 };
    let (hi, lo, m) = (limb(), limb(), limb());
    let x = ((hi as u128) << 64) | lo as u128;
    let got = pow64::times(U128 { hi, lo }, m).map(|x| ((x.hi as u128) << 64) | x.lo as u128);
    assert!(got == x.checked_mul(m as u128));
}

/// The reduction of a base against its scale on 64 bits, in `Fx64<32>` for
/// every raw value but zero, and in `Dec64<2>` for an 8-bit value at the
/// bottom or at the top of the word: the numerator times the scale is the
/// value times the denominator, and the two have no common factor left.
#[kani::proof]
#[kani::unwind(4)]
fn pow64_reduced() {
    let a: u64 = kani::any();
    kani::assume(a != 0);
    let (num, twos, fives) = pow64::reduced(a, pow64::fx_scale(32));
    assert!(fives == 0 && twos <= 32);
    assert!((num as u128) << 32 == (a as u128) << twos);
    assert!(twos == 0 || num & 1 == 1);
    let Some(scale) = pow64::dec_scale(2) else {
        return;
    };
    let a = (kani::any::<u8>() as u64) << if kani::any() { 56 } else { 0 };
    kani::assume(a != 0);
    let (num, twos, fives) = pow64::reduced(a, scale);
    assert!(twos <= 2 && fives <= 2);
    let den = (1u128 << twos)
        * if fives == 0 {
            1
        } else if fives == 1 {
            5
        } else {
            25
        };
    assert!(num as u128 * 100 == a as u128 * den);
    assert!(twos == 0 || num & 1 == 1);
    assert!(fives == 0 || num % 5 != 0);
}

/// The fixed powers on 64 bits, for every mode: `x^0` is one for every raw
/// value; zero to a positive power is zero and to a negative one `None`,
/// for every exponent.
#[kani::proof]
#[kani::unwind(34)]
fn powi64_trivial() {
    let raw: i64 = kani::any();
    let mode = any_mode();
    let fx = Fx64::<32>::from_raw(raw);
    let dec = Dec64::<2>::from_raw(raw);
    assert!(fx.checked_powi(0, mode).unwrap().raw() == 1 << 32);
    assert!(dec.checked_powi(0, mode).unwrap().raw() == 100);
    let n: i32 = kani::any();
    kani::assume(n != 0);
    let zero = Dec64::<2>::from_raw(0).checked_powi(n, mode);
    if n > 0 {
        assert!(zero.unwrap().raw() == 0);
    } else {
        assert!(zero.is_none());
    }
}

/// A square on 64 bits is the product of the value by itself, rounded
/// once, for every 8-bit raw value and every mode, in one binary and one
/// decimal format.
#[kani::proof]
#[kani::unwind(34)]
fn powi64_square_is_the_product() {
    let raw = kani::any::<i8>() as i64;
    let mode = any_mode();
    let fx = Fx64::<4>::from_raw(raw);
    assert!(fx.checked_powi(2, mode).map(Fx64::raw) == fx.checked_mul(fx, mode).map(Fx64::raw));
    let dec = Dec64::<1>::from_raw(raw);
    assert!(
        dec.checked_powi(2, mode).map(Dec64::raw) == dec.checked_mul(dec, mode).map(Dec64::raw)
    );
}

/// Zero to a power of the same 64-bit format, for every exponent and every
/// mode: zero for a positive exponent, `None` for a negative one, one for
/// zero.
#[kani::proof]
fn pow64_of_zero() {
    let exp: i64 = kani::any();
    let zero = Fx64::<32>::ZERO.checked_pow(Fx64::from_raw(exp), any_mode());
    if exp > 0 {
        assert!(zero.unwrap().raw() == 0);
    } else if exp < 0 {
        assert!(zero.is_none());
    } else {
        assert!(zero.unwrap().raw() == 1 << 32);
    }
}

/// The same in decimal, for 8-bit exponents: the reduction of the exponent
/// against a decimal scale.
#[kani::proof]
#[kani::unwind(4)]
fn pow64_of_zero_dec() {
    let exp = kani::any::<i8>() as i64;
    let zero = Dec64::<2>::ZERO.checked_pow(Dec64::from_raw(exp), any_mode());
    if exp > 0 {
        assert!(zero.unwrap().raw() == 0);
    } else if exp < 0 {
        assert!(zero.is_none());
    } else {
        assert!(zero.unwrap().raw() == 100);
    }
}

/// Is `out` a rounding per `mode` of `raw * c`, for a factor `c` known to
/// lie strictly between `lo / den` and `hi / den`? It is within one step of
/// the product, on the side of a directed mode, and within half a step for
/// a nearest mode, each up to the width of the enclosure. For 8-bit raw
/// values: every term stays below 2^62.
fn angle_within(raw: i64, out: i64, (lo, hi, den): (i64, i64, i64), mode: Rounding) -> bool {
    // a <= raw * c * den <= b.
    let (a, b) = if raw >= 0 {
        (raw * lo, raw * hi)
    } else {
        (raw * hi, raw * lo)
    };
    let o = out * den;
    let side = match mode {
        Rounding::Floor => o <= b,
        Rounding::Ceil => o >= a,
        Rounding::Trunc => {
            if raw >= 0 {
                o <= b
            } else {
                o >= a
            }
        }
        _ => 2 * o - den <= 2 * b && 2 * o + den >= 2 * a,
    };
    o - den < b && o + den > a && side
}

/// `180 / pi = 57.29577951308...`, between two fractions.
const DEGREES_BOUNDS: (i64, i64, i64) = (57_295_779_513, 57_295_779_514, 1_000_000_000);
/// `pi / 180 = 0.017453292519943...`, between two fractions.
const RADIANS_BOUNDS: (i64, i64, i64) = (17_453_292_519, 17_453_292_520, 1_000_000_000_000);

/// Is `out` a product of `raw` by a factor above one, or below one? It
/// has the sign of `raw` or is zero, and its magnitude is on the stated
/// side of that of `raw`.
fn scaled(raw: i64, out: i64, grows: bool) -> bool {
    let sign = out == 0 || (out < 0) == (raw < 0);
    let size = if grows {
        out.unsigned_abs() >= raw.unsigned_abs()
    } else {
        out.unsigned_abs() <= raw.unsigned_abs()
    };
    sign && size
}

/// Degrees and radians on 32 bits, every `i32` and every mode: no panic;
/// the degrees have the sign of the angle and are not smaller than it,
/// and `None` only for an angle whose degrees leave the range, beyond
/// `i32::MAX * pi / 180`; the radians have the sign of the angle or are
/// zero, and are not larger than it. The value is the subject of
/// `angle_small`, of `docs/math/angles.md` and of the tests.
#[kani::proof]
fn angle_total() {
    let raw: i32 = kani::any();
    let mode = any_mode();
    match Fx32::<24>::from_raw(raw).checked_to_degrees(mode) {
        Some(v) => assert!(
            raw != 0 && v.raw() != 0 && scaled(raw as i64, v.raw() as i64, true)
                || raw == 0 && v.raw() == 0
        ),
        None => assert!(raw.unsigned_abs() >= 37_480_661),
    }
    let clamped = Dec32::<2>::from_raw(raw).saturating_to_degrees(mode).raw();
    assert!(scaled(raw as i64, clamped as i64, true));
    let rad = Fx32::<24>::from_raw(raw).to_radians(mode).raw();
    assert!(scaled(raw as i64, rad as i64, false));
    let rad = Dec32::<2>::from_raw(raw).to_radians(mode).raw();
    assert!(scaled(raw as i64, rad as i64, false));
}

/// The same on 64 bits, every `i64` and every mode; `None` only beyond
/// `i64::MAX * pi / 180`.
#[kani::proof]
fn wide_angle_total() {
    let raw: i64 = kani::any();
    let mode = any_mode();
    match Fx64::<32>::from_raw(raw).checked_to_degrees(mode) {
        Some(v) => assert!(
            raw != 0 && v.raw() != 0 && scaled(raw, v.raw(), true) || raw == 0 && v.raw() == 0
        ),
        None => assert!(raw.unsigned_abs() >= 160_978_210_179_491_619),
    }
    let clamped = Dec64::<9>::from_raw(raw).saturating_to_degrees(mode).raw();
    assert!(scaled(raw, clamped, true));
    let rad = Fx64::<32>::from_raw(raw).to_radians(mode).raw();
    assert!(scaled(raw, rad, false));
    let rad = Dec64::<9>::from_raw(raw).to_radians(mode).raw();
    assert!(scaled(raw, rad, false));
}

/// Degrees and radians of every 8-bit raw value, in every mode, through
/// the kernel of each width: each result is a rounding per the mode of the
/// product by a factor enclosed to ten digits.
#[kani::proof]
fn angle_small() {
    let raw: i8 = kani::any();
    let mode = any_mode();
    let deg = crate::angle::degrees(raw as i32, mode);
    assert!(angle_within(raw as i64, deg, DEGREES_BOUNDS, mode));
    let rad = crate::angle::radians(raw as i32, mode);
    assert!(angle_within(raw as i64, rad as i64, RADIANS_BOUNDS, mode));
    let deg = crate::angle::degrees_wide(raw as i64, mode);
    assert!(angle_within(raw as i64, deg as i64, DEGREES_BOUNDS, mode));
    let rad = crate::angle::radians_wide(raw as i64, mode);
    assert!(angle_within(raw as i64, rad, RADIANS_BOUNDS, mode));
}

/// The saturating forms of the operations that fail on an overflow only, on
/// the 32-bit types, for every `i32`: no panic, and each is the exact wide
/// result clamped to the range, so the bound is on the side of that result.
#[kani::proof]
fn saturating_overflow_total() {
    let (a, b, c): (i32, i32, i32) = (kani::any(), kani::any(), kani::any());
    let mode = any_mode();
    let clamp = |w: i64| sat_i32(w) as i64;
    assert!(Fx32::<24>::saturating_from_int(a).raw() as i64 == clamp((a as i64) << 24));
    assert!(Dec32::<2>::saturating_from_int(a).raw() as i64 == clamp(a as i64 * 100));
    let (x, d) = (Fx32::<16>::from_raw(a), Dec32::<2>::from_raw(a));
    assert!(x.saturating_rescale::<24>(mode).raw() as i64 == clamp((a as i64) << 8));
    assert!(d.saturating_rescale::<4>(mode).raw() as i64 == clamp(a as i64 * 100));
    assert!(Some(x.saturating_rescale::<3>(mode)) == x.checked_rescale::<3>(mode));
    assert!(Some(d.saturating_rescale::<0>(mode)) == d.checked_rescale::<0>(mode));
    let total = clamp(a as i64 + b as i64 + c as i64);
    let xs = [x, Fx32::from_raw(b), Fx32::from_raw(c)];
    assert!(Fx32::saturating_sum(&xs).raw() as i64 == total);
    let ds = [d, Dec32::from_raw(b), Dec32::from_raw(c)];
    assert!(Dec32::saturating_sum(&ds).raw() as i64 == total);
}

/// The saturating product by an integer, on the four types, for every pair
/// of integers: the wide product clamped to the range.
#[kani::proof]
fn saturating_mul_int_total() {
    let (a, k): (i32, i32) = (kani::any(), kani::any());
    let want = sat_i32(a as i64 * k as i64);
    assert!(Fx32::<24>::from_raw(a).saturating_mul_int(k).raw() == want);
    assert!(Dec32::<2>::from_raw(a).saturating_mul_int(k).raw() == want);
    let (a, k): (i64, i64) = (kani::any(), kani::any());
    let want = a.saturating_mul(k);
    assert!(Fx64::<32>::from_raw(a).saturating_mul_int(k).raw() == want);
    assert!(Dec64::<9>::from_raw(a).saturating_mul_int(k).raw() == want);
}

/// The same forms on the 64-bit types, for every `i64`, and the return to
/// 32 bits: the raw value clamped to an `i32`.
#[kani::proof]
fn wide_saturating_overflow_total() {
    let (a, b, c): (i64, i64, i64) = (kani::any(), kani::any(), kani::any());
    let mode = any_mode();
    assert!(Fx64::<32>::saturating_from_int(a).raw() == sat_i64((a as i128) << 32));
    assert!(Dec64::<9>::saturating_from_int(a).raw() == sat_i64(a as i128 * 1_000_000_000));
    let (x, d) = (Fx64::<16>::from_raw(a), Dec64::<2>::from_raw(a));
    assert!(x.saturating_rescale::<48>(mode).raw() == sat_i64((a as i128) << 32));
    assert!(d.saturating_rescale::<5>(mode).raw() == sat_i64(a as i128 * 1000));
    assert!(Some(x.saturating_rescale::<3>(mode)) == x.checked_rescale::<3>(mode));
    assert!(Some(d.saturating_rescale::<1>(mode)) == d.checked_rescale::<1>(mode));
    let total = sat_i64(a as i128 + b as i128 + c as i128);
    let xs = [x, Fx64::from_raw(b), Fx64::from_raw(c)];
    assert!(Fx64::saturating_sum(&xs).raw() == total);
    let ds = [d, Dec64::from_raw(b), Dec64::from_raw(c)];
    assert!(Dec64::saturating_sum(&ds).raw() == total);
    assert!(x.saturating_to_fx32().raw() == sat_i32(a));
    assert!(d.saturating_to_dec32().raw() == sat_i32(a));
}

/// An 8-bit value, or one of the two ends of an `i32`.
fn small_or_end_32() -> i32 {
    match kani::any::<u8>() % 3 {
        0 => i32::MIN,
        1 => i32::MAX,
        _ => kani::any::<i8>() as i32,
    }
}

/// An 8-bit value, or one of the two ends of an `i64`.
fn small_or_end_64() -> i64 {
    match kani::any::<u8>() % 3 {
        0 => i64::MIN,
        1 => i64::MAX,
        _ => kani::any::<i8>() as i64,
    }
}

/// The saturating quotients and reciprocal of the 32-bit types, for the
/// 8-bit raw values and the two ends: `None` exactly for a zero divisor or
/// a zero operand; the checked result wherever there is one; otherwise the
/// bound on the side of the true result, which is `MAX` for the two
/// quotients (`MIN / -1`). The checked forms have their own harnesses over
/// every input.
#[kani::proof]
fn saturating_quotients_small() {
    let (a, k) = (small_or_end_32(), small_or_end_32());
    let mode = any_mode();
    let x = Fx32::<24>::from_raw(a);
    let sat = x.saturating_div_int(k, mode);
    assert!(sat.is_none() == (k == 0));
    match x.checked_div_int(k, mode) {
        Some(v) => assert!(sat == Some(v)),
        None => assert!(k == 0 || (a == i32::MIN && k == -1 && sat == Some(Fx32::MAX))),
    }
    let quotient = Dec32::<2>::from_raw(a).saturating_div_euclid(Dec32::from_raw(k));
    assert!(quotient.is_none() == (k == 0));
    match a.checked_div_euclid(k) {
        Some(q) => assert!(quotient == Some(q)),
        None => assert!(k == 0 || quotient == Some(i32::MAX)),
    }
    let recip = x.saturating_recip(mode);
    assert!(recip.is_none() == (a == 0));
    match x.checked_recip(mode) {
        Some(v) => assert!(recip == Some(v)),
        None => assert!(a == 0 || recip == Some(if a < 0 { Fx32::MIN } else { Fx32::MAX })),
    }
}

/// The same on the 64-bit types.
#[kani::proof]
fn wide_saturating_quotients_small() {
    let (a, k) = (small_or_end_64(), small_or_end_64());
    let mode = any_mode();
    let x = Fx64::<32>::from_raw(a);
    let sat = x.saturating_div_int(k, mode);
    assert!(sat.is_none() == (k == 0));
    match x.checked_div_int(k, mode) {
        Some(v) => assert!(sat == Some(v)),
        None => assert!(k == 0 || (a == i64::MIN && k == -1 && sat == Some(Fx64::MAX))),
    }
    let quotient = Dec64::<9>::from_raw(a).saturating_div_euclid(Dec64::from_raw(k));
    assert!(quotient.is_none() == (k == 0));
    match a.checked_div_euclid(k) {
        Some(q) => assert!(quotient == Some(q)),
        None => assert!(k == 0 || quotient == Some(i64::MAX)),
    }
    let recip = x.saturating_recip(mode);
    assert!(recip.is_none() == (a == 0));
    match x.checked_recip(mode) {
        Some(v) => assert!(recip == Some(v)),
        None => assert!(a == 0 || recip == Some(if a < 0 { Fx64::MIN } else { Fx64::MAX })),
    }
}

/// The saturating dot product of two terms on 64 bits, for the 8-bit raw
/// values and the two ends: `None` exactly for two lengths; otherwise the
/// exact total of the two products clamped to an `i64`, on the side of
/// that total even where it leaves 128 bits.
#[kani::proof]
fn wide_saturating_dot_small() {
    let (a, b) = (small_or_end_64(), small_or_end_64());
    let (c, e) = (small_or_end_64(), small_or_end_64());
    let mode = any_mode();
    let xs = [Fx64::<0>::from_raw(a), Fx64::from_raw(b)];
    let ys = [Fx64::<0>::from_raw(c), Fx64::from_raw(e)];
    // At the scale one the total is the sum of the two products, exactly.
    // Only `MIN * MIN` twice leaves an `i128`, upwards.
    let want = match ((a as i128) * (c as i128)).checked_add((b as i128) * (e as i128)) {
        Some(total) => sat_i64(total),
        None => i64::MAX,
    };
    assert!(Fx64::saturating_dot(&xs, &ys, mode).map(Fx64::raw) == Some(want));
    assert!(Fx64::saturating_dot(&xs[..1], &ys, mode).is_none());
    let us = [Dec64::<0>::from_raw(a), Dec64::from_raw(b)];
    let vs = [Dec64::<0>::from_raw(c), Dec64::from_raw(e)];
    assert!(Dec64::saturating_dot(&us, &vs, mode).map(Dec64::raw) == Some(want));
}

/// The product and the quotient of two decimals into a third format, for
/// the 8-bit raw values and the two ends, to fewer digits and to more: the
/// checked result wherever there is one; otherwise the bound of the sign of
/// the result; `None` exactly for a zero divisor.
#[kani::proof]
fn dec_saturating_to_small() {
    let (a, b) = (small_or_end_32(), small_or_end_32());
    let mode = any_mode();
    let negative = (a < 0) != (b < 0);
    let (x, y) = (Dec32::<2>::from_raw(a), Dec32::<3>::from_raw(b));
    let product: Dec32<2> = x.saturating_mul_to(y, mode);
    match x.checked_mul_to::<3, 2>(y, mode) {
        Some(v) => assert!(product == v),
        None => assert!(product == if negative { Dec32::MIN } else { Dec32::MAX }),
    }
    let (x, y) = (Dec32::<0>::from_raw(a), Dec32::<0>::from_raw(b));
    let product: Dec32<9> = x.saturating_mul_to(y, mode);
    match x.checked_mul_to::<0, 9>(y, mode) {
        Some(v) => assert!(product == v),
        None => assert!(product == if negative { Dec32::MIN } else { Dec32::MAX }),
    }
    let y = Dec32::<9>::from_raw(b);
    let quotient: Option<Dec32<9>> = x.saturating_div_to(y, mode);
    assert!(quotient.is_none() == (b == 0));
    match x.checked_div_to::<9, 9>(y, mode) {
        Some(v) => assert!(quotient == Some(v)),
        None => assert!(b == 0 || quotient == Some(if negative { Dec32::MIN } else { Dec32::MAX })),
    }
    let (x, y) = (Dec32::<9>::from_raw(a), Dec32::<9>::from_raw(b));
    let quotient: Option<Dec32<0>> = x.saturating_div_to(y, mode);
    assert!(quotient.is_none() == (b == 0));
    match x.checked_div_to::<9, 0>(y, mode) {
        Some(v) => assert!(quotient == Some(v)),
        // Only `MIN / -ULP` leaves the range here, upwards.
        None => assert!(b == 0 || (a == i32::MIN && b == -1 && quotient == Some(Dec32::MAX))),
    }
}

/// The table lookup held at its ends, on a table of two points, for every
/// value at or outside the ends: the first value of the table at and below
/// the first point, the last one at and above the last point; `None` for
/// two lengths.
#[kani::proof]
fn saturating_interp_ends() {
    let (x, x0, x1): (i32, i32, i32) = (kani::any(), kani::any(), kani::any());
    kani::assume(x0 < x1 && (x <= x0 || x >= x1));
    let mode = any_mode();
    let want = if x <= x0 { 0 } else { 1 };
    let ys = [
        Fx32::<8>::from_raw(kani::any()),
        Fx32::from_raw(kani::any()),
    ];
    let xs = [Fx32::<16>::from_raw(x0), Fx32::from_raw(x1)];
    let got = Fx32::<16>::from_raw(x).saturating_interp(&xs, &ys, mode);
    assert!(got == Some(ys[want]));
    assert!(
        Fx32::<16>::from_raw(x)
            .saturating_interp(&xs, &ys[..1], mode)
            .is_none()
    );
    let ys = [
        Dec32::<2>::from_raw(kani::any()),
        Dec32::from_raw(kani::any()),
    ];
    let xs = [Dec32::<4>::from_raw(x0), Dec32::from_raw(x1)];
    let got = Dec32::<4>::from_raw(x).saturating_interp(&xs, &ys, mode);
    assert!(got == Some(ys[want]));
}

/// The same on the 64-bit types.
#[kani::proof]
fn wide_saturating_interp_ends() {
    let (x, x0, x1): (i64, i64, i64) = (kani::any(), kani::any(), kani::any());
    kani::assume(x0 < x1 && (x <= x0 || x >= x1));
    let mode = any_mode();
    let want = if x <= x0 { 0 } else { 1 };
    let ys = [
        Fx64::<8>::from_raw(kani::any()),
        Fx64::from_raw(kani::any()),
    ];
    let xs = [Fx64::<16>::from_raw(x0), Fx64::from_raw(x1)];
    let got = Fx64::<16>::from_raw(x).saturating_interp(&xs, &ys, mode);
    assert!(got == Some(ys[want]));
    assert!(
        Fx64::<16>::from_raw(x)
            .saturating_interp(&xs, &ys[..1], mode)
            .is_none()
    );
    let ys = [
        Dec64::<2>::from_raw(kani::any()),
        Dec64::from_raw(kani::any()),
    ];
    let xs = [Dec64::<4>::from_raw(x0), Dec64::from_raw(x1)];
    let got = Dec64::<4>::from_raw(x).saturating_interp(&xs, &ys, mode);
    assert!(got == Some(ys[want]));
}
