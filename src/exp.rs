//! Exponentials in base 2, e and 10: one kernel for `2^f`, an argument
//! reduction by a single wide product, and one rounding with an explicit
//! error bound. See `docs/math/exp.md` for the derivation of the bound.

use crate::Rounding;
use crate::convert::{at, to_i32};
use crate::wide::U128;

/// `round(2^(i/32) * 2^62)` for `i` in `0..32`.
const EXP2_TABLE: [u64; 32] = [
    0x4000000000000000,
    0x4166c34c5615d0ec,
    0x42d561b3e6243d8a,
    0x444c0740496d4294,
    0x45cae0f1f545eb73,
    0x47521cc5a2e6a9e0,
    0x48e1e9b9d588e19b,
    0x4a7a77d47f7b84b1,
    0x4c1bf828c6dc54b8,
    0x4dc69cdceaa72a9c,
    0x4f7a993048d088d7,
    0x513821818624b40c,
    0x52ff6b54d8a89c75,
    0x54d0ad5a753e077c,
    0x56ac1f752150a563,
    0x5891fac0e95612c8,
    0x5a827999fcef3242,
    0x5c7dd7a3b17dcf75,
    0x5e8451cfac061b5f,
    0x6096266533384a2b,
    0x62b39508aa836d6f,
    0x64dcdec3371793d1,
    0x6712460a8fc24072,
    0x69540ec8f895722d,
    0x6ba27e656b4eb57a,
    0x6dfddbcbed791bab,
    0x70666f76154a7089,
    0x72dc8373be41a454,
    0x75606373ee921c97,
    0x77f25ccdee6d7ae6,
    0x7a92be8a92436616,
    0x7d41d96db915019d,
];

/// `round((ln 2 / 32)^n / n! * 2^64)` for `n` in `1..=8`: the Taylor
/// coefficients of `2^(z/32) - 1`.
const EXP2_POLY: [u64; 8] = [
    0x058b90bfbe8e7bcd,
    0x000f5fdeffc162c7,
    0x00001c6b08d704a1,
    0x000000276556df75,
    0x000000002bb0ffcf,
    0x0000000000286122,
    0x0000000000001ffd,
    0x0000000000000016,
];

/// `1 / 10^d` for `d` in `0..=9`, as `(mantissa, shift)`: the value is
/// `mantissa / 2^shift`, with `mantissa` in `[2^63, 2^64)` rounded to
/// nearest.
const INV_POW10: [(u64, u32); 10] = [
    (0x8000000000000000, 63),
    (0xcccccccccccccccd, 67),
    (0xa3d70a3d70a3d70a, 70),
    (0x83126e978d4fdf3b, 73),
    (0xd1b71758e219652c, 77),
    (0xa7c5ac471b478423, 80),
    (0x8637bd05af6c69b6, 83),
    (0xd6bf94d5e57a42bc, 87),
    (0xabcc77118461cefd, 90),
    (0x89705f4136b4a597, 93),
];

/// `log2(e) / 10^d`, in the same form.
const LOG2_E_POW10: [(u64, u32); 10] = [
    (0xb8aa3b295c17f0bc, 63),
    (0x93bb62877cdff3c9, 66),
    (0xec5f040bfaffec75, 70),
    (0xbd18d009959989f8, 73),
    (0x97470cd477ae07f9, 76),
    (0xf20b47ba59167328, 80),
    (0xc1a29fc8474528ed, 83),
    (0x9ae87fd36c3753f1, 86),
    (0xf7da661f138bb981, 90),
    (0xc64851b276096134, 93),
];

/// `log2(10) / 10^d`, in the same form.
const LOG2_10_POW10: [(u64, u32); 10] = [
    (0xd49a784bcd1b8afe, 62),
    (0xaa152d0970e2d598, 65),
    (0x8810f0d45a4f1147, 68),
    (0xd9b4b486f6e4e871, 72),
    (0xae2a2a059250b9f4, 75),
    (0x8b54ee6adb73c7f6, 78),
    (0xdeee4a449252d98a, 82),
    (0xb2583b6a0ea8ae08, 85),
    (0x8eacfc54d886f1a0, 88),
    (0xe447fa215a71829a, 92),
];

/// `10^n` for `n` in `0..=9`.
const POW10: [u32; 10] = [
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

/// Bound on the error of the mantissa handed to the final rounding, in
/// units of 2^-62: 8 for the kernel, 24 for the reduced argument.
const MANTISSA_ERR: u64 = 64;

/// `2^f * 2^62` for `f = frac / 2^64` in `[0, 1)`: within 8 of the true
/// value, which lies in `[2^62, 2^63)`. Exact for `frac == 0`. The two
/// early returns are unreachable: both indices are in range.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "n > 0 in the loop; p is below the sum of the coefficients, itself below 2^59, like each coefficient; t < 2^63 and the high half of t * p is below 2^58"
)]
const fn exp2_frac(frac: u64) -> u64 {
    // f = i/32 + z/(32 * 2^64): the table gives 2^(i/32), the polynomial
    // p = 2^(z/32) - 1 as a fraction of 2^64.
    let i = (frac >> 59) as usize;
    let z = frac << 5;
    let mut p = 0u64;
    let mut n = EXP2_POLY.len();
    while n > 0 {
        n -= 1;
        let Some(c) = at(&EXP2_POLY, n) else {
            return 0;
        };
        // p stays below 2^59 (p < 0.022 * 2^64): the sum cannot overflow.
        p = U128::mul(p + c, z).hi;
    }
    let Some(t) = at(&EXP2_TABLE, i) else {
        return 0;
    };
    // t < 2^63 and the product is below 2^58: no overflow.
    t + U128::mul(t, p).hi
}

/// Split `t = ±mag * mant / 2^shift` into `floor(t)` and the fraction of
/// `t` as a multiple of 2^-64, truncated. `shift` is in `62..=93`.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "whole < 2^34; each shift count is computed in the branch where it is not negative, shift being in 62..=93"
)]
const fn exp2_reduce(neg: bool, mag: u32, mant: u64, shift: u32) -> (i64, u64) {
    // Below 2^96; its integer part is below 2^34.
    let prod = U128::mul(mag as u64, mant);
    let int = prod.shr(shift);
    let rest = prod.sub(int.shl(shift));
    // int < 2^34: it keeps its value as an i64.
    let whole = int.lo.cast_signed();
    let (k, rest) = if !neg {
        (whole, rest)
    } else if rest.hi == 0 && rest.lo == 0 {
        (-whole, rest)
    } else {
        // -(int + rest) = -(int + 1) + (1 - rest).
        (-whole - 1, U128::ONE.shl(shift).sub(rest))
    };
    let frac = if shift >= 64 {
        rest.shr(shift - 64).lo
    } else {
        rest.shl(64 - shift).lo
    };
    (k, frac)
}

/// `2^(k + frac / 2^64) * scale`, rounded per `mode`; `None` if the result
/// is above `i32::MAX`. See [`exp2_magnitude`].
pub(crate) const fn exp2_round(
    k: i64,
    frac: u64,
    scale: u32,
    exact: bool,
    mode: Rounding,
) -> Option<i32> {
    match exp2_magnitude(k, frac, scale, exact, mode) {
        // The magnitude is below 2^32 times the scale, itself below 2^31:
        // it keeps its value as an i64, and to_i32 tests the range.
        Some(r) => to_i32(r.cast_signed()),
        None => None,
    }
}

/// `2^(k + frac / 2^64) * scale`, rounded per `mode`; `None` if the result
/// does not fit in 64 bits (the caller checks the range). The result is
/// below 2^32 times the scale.
/// `scale` is below 2^31. With `exact`, the exponent is the true one and
/// `frac` is zero: the result is correctly rounded. Otherwise the exponent
/// is within 66 * 2^-64 of the true one, and the result is faithful: the
/// directed modes round the lower or the upper end of the error interval.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "-64 <= k <= 31 after the two returns above: 62 - k is in 31..=126"
)]
pub(crate) const fn exp2_magnitude(
    k: i64,
    frac: u64,
    scale: u32,
    exact: bool,
    mode: Rounding,
) -> Option<u64> {
    if k >= 32 {
        // At least 2^32 * (1 - 2^-30): above the range in every mode.
        return None;
    }
    if k <= -65 {
        // Positive and below 2^-33: under half a step.
        return Some(match mode {
            Rounding::Ceil => 1,
            _ => 0,
        });
    }
    // The result is wide / 2^(62 - k), with wide below 2^95.
    let wide = U128::mul(exp2_frac(frac), scale as u64);
    let err = U128 {
        hi: 0,
        lo: if exact {
            0
        } else {
            MANTISSA_ERR * scale as u64
        },
    };
    // wide >= 2^62 * scale > err.
    let wide = match mode {
        Rounding::Floor | Rounding::Trunc => wide.sub(err),
        Rounding::Ceil => wide.add(err),
        _ => wide,
    };
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "-64 <= k <= 31 after the two returns above: 62 - k is in 31..=126"
    )]
    let places = (62 - k) as u32;
    let r = wide.shr_round(places, mode);
    if r.hi == 0 { Some(r.lo) } else { None }
}

/// The general path: `2^(raw * c) * scale`, for the constant
/// `c = mant / 2^shift`.
const fn exp2_scaled(raw: i32, mant: u64, shift: u32, scale: u32, mode: Rounding) -> Option<i32> {
    let (k, frac) = exp2_reduce(raw.is_negative(), raw.unsigned_abs(), mant, shift);
    exp2_round(k, frac, scale, false, mode)
}

/// `2^x` for `x = raw / 2^f`, as a raw value of the same format.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "f is the F of an Fx32, in 1..=30 in this branch: 2^f - 1 and 64 - f are positive"
)]
pub(crate) const fn fx_exp2(raw: i32, f: u32, mode: Rounding) -> Option<i32> {
    // The reduction is exact: the integer and fraction bits of the value.
    let frac = if f == 0 {
        0
    } else {
        // The bits of raw: its low f bits are the fraction, whatever its sign.
        ((raw.cast_unsigned() as u64) & ((1 << f) - 1)) << (64 - f)
    };
    exp2_round((raw >> f) as i64, frac, 1 << f, frac == 0, mode)
}

/// `e^x` for `x = raw / 2^f`.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "the constant shift is 63 and f, the F of an Fx32, is at most 30"
)]
pub(crate) const fn fx_exp(raw: i32, f: u32, mode: Rounding) -> Option<i32> {
    if raw == 0 {
        return Some(1 << f);
    }
    let (mant, shift) = LOG2_E_POW10[0];
    exp2_scaled(raw, mant, shift + f, 1 << f, mode)
}

/// `10^x` for `x = raw / 2^f`.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "f is the F of an Fx32, at most 30: 2^f - 1 fits an i32; the constant shift is 62"
)]
pub(crate) const fn fx_exp10(raw: i32, f: u32, mode: Rounding) -> Option<i32> {
    if raw >= 0 && raw & ((1 << f) - 1) == 0 {
        // A non-negative integer: 10^n * 2^f, exact when it fits.
        let n = raw >> f;
        if n > 9 {
            return None;
        }
        // 0 <= n <= 9, and the product is tested against i32::MAX.
        return match at(&POW10, n.unsigned_abs() as usize) {
            Some(p) if (p as u64) << f <= i32::MAX as u64 => Some((p << f).cast_signed()),
            _ => None,
        };
    }
    let (mant, shift) = LOG2_10_POW10[0];
    exp2_scaled(raw, mant, shift + f, 1 << f, mode)
}

/// `2^x` for `x = raw / 10^d`.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "step is a power of ten, at least 1: neither zero nor -1"
)]
pub(crate) const fn dec_exp2(raw: i32, d: usize, mode: Rounding) -> Option<i32> {
    let (Some(scale), Some((mant, shift))) = (at(&POW10, d), at(&INV_POW10, d)) else {
        return None;
    };
    // The scale is at most 10^9: it keeps its value as an i32.
    let step = scale.cast_signed();
    if raw % step == 0 {
        // An integer n: 2^n * 10^d, rounded from its exact value.
        return exp2_round((raw / step) as i64, 0, scale, true, mode);
    }
    exp2_scaled(raw, mant, shift, scale, mode)
}

/// `e^x` for `x = raw / 10^d`.
pub(crate) const fn dec_exp(raw: i32, d: usize, mode: Rounding) -> Option<i32> {
    let (Some(scale), Some((mant, shift))) = (at(&POW10, d), at(&LOG2_E_POW10, d)) else {
        return None;
    };
    if raw == 0 {
        // The scale is at most 10^9: it keeps its value as an i32.
        return Some(scale.cast_signed());
    }
    exp2_scaled(raw, mant, shift, scale, mode)
}

/// `10^x` for `x = raw / 10^d`.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "step is a power of ten, at least 1: neither zero nor -1; the quotient is an i32 and d <= 9"
)]
pub(crate) const fn dec_exp10(raw: i32, d: usize, mode: Rounding) -> Option<i32> {
    let (Some(scale), Some((mant, shift))) = (at(&POW10, d), at(&LOG2_10_POW10, d)) else {
        return None;
    };
    // The scale is at most 10^9: it keeps its value as an i32.
    let step = scale.cast_signed();
    if raw % step == 0 {
        // An integer n: 10^(n + d). Exact when 0 <= n + d <= 9; above, out
        // of range; below, the general path rounds a value under 1/10.
        // d <= 9, an index of POW10.
        let e = (raw / step) as i64 + d.cast_signed() as i64;
        if e > 9 {
            return None;
        }
        if e >= 0 {
            #[expect(
                clippy::cast_possible_truncation,
                reason = "0 <= e <= 9 in this branch"
            )]
            let index = e.unsigned_abs() as usize;
            // A power of ten below 2^31.
            return match at(&POW10, index) {
                Some(p) => Some(p.cast_signed()),
                None => None,
            };
        }
    }
    exp2_scaled(raw, mant, shift, scale, mode)
}

#[cfg(test)]
#[allow(
    clippy::indexing_slicing,
    reason = "test code: an index out of range fails the test"
)]
mod tests {
    use super::*;
    use crate::big::{self, Base, Big, FRAC, exp_ref, ln2, ln10};
    use std::cmp::Ordering;

    /// `round(x * 2^bits)` for a fixed-point real `x`.
    fn round_at(x: &Big, bits: u32) -> u128 {
        x.add(&Big::from_u64(1).shl(FRAC - bits - 1))
            .shr(FRAC - bits)
            .low_u128()
    }

    #[test]
    fn table_is_two_to_the_i_over_32() {
        assert_eq!(EXP2_TABLE.len(), 32);
        for (i, &t) in EXP2_TABLE.iter().enumerate() {
            // 2^(i/32) = e^(i ln2 / 32), scaled by 2^62.
            let want = exp_ref(Base::Two, i as i64, 32, 1);
            assert_eq!(t as u128, round_at(&want, 62), "entry {i}");
        }
    }

    #[test]
    fn polynomial_is_the_taylor_series() {
        // c_n = (ln2 / 32)^n / n!
        let step = ln2().div_u64(32);
        let mut c = Big::real(1);
        for (n, &got) in EXP2_POLY.iter().enumerate() {
            c = c.mul_real(&step).div_u64(n as u64 + 1);
            assert_eq!(got as u128, round_at(&c, 64), "coefficient {}", n + 1);
        }
    }

    /// `mantissa / 2^shift` is the rounding of `c / 10^d` to 64 significant
    /// bits: the mantissa is normalised and `|mantissa - c 2^shift / 10^d|`
    /// is at most one half. `c` is given through its inverse `1 / c`, so
    /// that the check needs no division: with `m` the mantissa,
    /// `|m * inv_c * 10^d - 2^shift| <= inv_c * 10^d / 2`.
    fn check_constants(name: &str, table: &[(u64, u32); 10], inv_c: &Big) {
        for (d, &(m, shift)) in table.iter().enumerate() {
            assert!(m >= 1 << 63, "{name}[{d}] is not normalised");
            assert!((62..=93).contains(&shift), "{name}[{d}] shift");
            let unit = inv_c.mul_u64(10u64.pow(d as u32));
            let diff = unit.mul_u64(m).abs_diff(&Big::real(1).shl(shift));
            // Half a unit, plus the truncation of the reference.
            let bound = unit.shr(1).add(&Big::from_u64(1).shl(FRAC - 150));
            assert!(
                diff.cmp(&bound) != Ordering::Greater,
                "{name}[{d}] is not the nearest mantissa"
            );
        }
    }

    #[test]
    fn reduction_constants_are_rounded_to_nearest() {
        check_constants("INV_POW10", &INV_POW10, &Big::real(1));
        // 1 / log2(e) = ln 2 and 1 / log2(10) = ln 2 / ln 10 would need a
        // division; instead check log2(10) through ln 10 = log2(10) * ln 2.
        check_constants("LOG2_E_POW10", &LOG2_E_POW10, &ln2());
        for (d, &(m, shift)) in LOG2_10_POW10.iter().enumerate() {
            assert!(m >= 1 << 63);
            assert!((62..=93).contains(&shift));
            // |m * ln2 * 10^d - ln10 * 2^shift| <= ln2 * 10^d / 2.
            let unit = ln2().mul_u64(10u64.pow(d as u32));
            let diff = unit.mul_u64(m).abs_diff(&ln10().shl(shift));
            let bound = unit.shr(1).add(&Big::from_u64(1).shl(FRAC - 150));
            assert!(diff.cmp(&bound) != Ordering::Greater, "LOG2_10_POW10[{d}]");
        }
        for (n, &p) in POW10.iter().enumerate() {
            assert_eq!(p as u64, 10u64.pow(n as u32));
        }
    }

    /// A deterministic 64-bit sequence (SplitMix64).
    fn next(state: &mut u64) -> u64 {
        *state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = *state;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    /// The fractions used to measure the kernel: both ends of each of the
    /// 32 table intervals, single bits, and a pseudo-random sample.
    fn fractions() -> std::vec::Vec<u64> {
        let mut v = std::vec![0, 1, u64::MAX, u64::MAX - 1];
        for i in 0..32u64 {
            for d in [0, 1, 2, (1 << 58), (1 << 59) - 2, (1 << 59) - 1] {
                v.push((i << 59) + d);
            }
        }
        for b in 0..64 {
            v.push(1 << b);
            v.push(u64::MAX << b);
        }
        let mut s = 7;
        for _ in 0..20_000 {
            v.push(next(&mut s));
        }
        v
    }

    /// `|exp2_frac(frac) - 2^f * 2^62|` in units of 2^-8 (so 256 is one
    /// unit of the mantissa).
    fn kernel_error(frac: u64) -> u128 {
        // 2^f = e^(frac * ln2 / 2^64).
        let y = ln2().mul_u64(frac).shr(64);
        let truth = big::exp_real(&y);
        let got = Big::from_u64(exp2_frac(frac)).shl(FRAC - 62);
        got.abs_diff(&truth).shr(FRAC - 62 - 8).low_u128()
    }

    #[test]
    fn kernel_error_is_within_its_bound() {
        assert_eq!(exp2_frac(0), 1 << 62);
        let mut worst = 0;
        for frac in fractions() {
            let m = exp2_frac(frac);
            assert!((1 << 62..1 << 63).contains(&m), "{frac:#x}");
            worst = worst.max(kernel_error(frac));
        }
        // The derivation gives 8 units; the measured worst case is recorded
        // in docs/math/exp.md and must not grow past it.
        assert!(worst <= 8 * 256, "worst kernel error {} / 256", worst);
        std::println!("worst kernel error: {} / 256 units of 2^-62", worst);
    }

    /// `|m - 2^(t - k) * 2^62|` in units of 2^-8, where `(k, m)` is what
    /// the general path computes for the argument `raw` and `t` is the
    /// true exponent `raw * log2(base) / den`.
    fn mantissa_error(base: Base, raw: i32, den: u64, mant: u64, shift: u32) -> Option<u128> {
        let (k, frac) = exp2_reduce(raw < 0, raw.unsigned_abs(), mant, shift);
        if !(-64..32).contains(&k) {
            return None;
        }
        // base^(raw / den) = 2^t, scaled to the units of the mantissa.
        let truth = exp_ref(base, raw as i64, den, 1).shl((62 - k) as u32);
        let got = Big::real(exp2_frac(frac));
        Some(got.abs_diff(&truth).shr(FRAC - 8).low_u128())
    }

    #[test]
    fn mantissa_error_is_within_its_bound() {
        let mut s = 2024;
        let mut worst = 0;
        let mut measured = 0u32;
        let mut sample = |base: Base, den: u64, mant: u64, shift: u32, s: &mut u64| {
            // Arguments with an exponent in (-64, 32): |x| below 64 / log2(base).
            let log2_base = match base {
                Base::Two => 1,
                Base::E => 1,
                Base::Ten => 3,
            };
            let span = (64 * den / log2_base).min(i32::MAX as u64);
            for i in 0..600 {
                let mag = (next(s) % (span + 1)) as i32;
                let raw = if i % 2 == 0 { mag } else { -mag };
                if let Some(e) = mantissa_error(base, raw, den, mant, shift) {
                    worst = worst.max(e);
                    measured += 1;
                }
            }
        };
        for f in 0..=30 {
            let den = 1u64 << f;
            let (m, sh) = LOG2_E_POW10[0];
            sample(Base::E, den, m, sh + f, &mut s);
            let (m, sh) = LOG2_10_POW10[0];
            sample(Base::Ten, den, m, sh + f, &mut s);
        }
        for d in 0..10 {
            let den = 10u64.pow(d as u32);
            let (m, sh) = INV_POW10[d];
            sample(Base::Two, den, m, sh, &mut s);
            let (m, sh) = LOG2_E_POW10[d];
            sample(Base::E, den, m, sh, &mut s);
            let (m, sh) = LOG2_10_POW10[d];
            sample(Base::Ten, den, m, sh, &mut s);
        }
        assert!(measured > 30_000, "only {measured} arguments in range");
        // The derivation gives 8 (kernel) + 24 (reduced argument) units;
        // MANTISSA_ERR is twice that.
        assert!(worst <= 32 * 256, "worst mantissa error {} / 256", worst);
        // The stated bound eta = 2^-25 is derived from this value.
        assert_eq!(MANTISSA_ERR, 2 * 32);
        std::println!("worst mantissa error: {} / 256 units of 2^-62", worst);
    }

    #[test]
    fn reduce_splits_the_product() {
        let mut s = 99;
        for _ in 0..20_000 {
            let mag = next(&mut s) as u32 >> (next(&mut s) % 32);
            let mant = next(&mut s) | (1 << 63);
            let shift = 62 + (next(&mut s) % 32) as u32;
            let prod = mag as u128 * mant as u128;
            let (int, rest) = (prod >> shift, prod & ((1 << shift) - 1));
            let align = |r: u128| {
                if shift >= 64 {
                    (r >> (shift - 64)) as u64
                } else {
                    (r << (64 - shift)) as u64
                }
            };
            assert_eq!(
                exp2_reduce(false, mag, mant, shift),
                (int as i64, align(rest)),
                "+{mag} * {mant:#x} >> {shift}"
            );
            let want = if rest == 0 {
                (-(int as i64), 0)
            } else {
                (-(int as i64) - 1, align((1 << shift) - rest))
            };
            assert_eq!(
                exp2_reduce(true, mag, mant, shift),
                want,
                "-{mag} * {mant:#x} >> {shift}"
            );
        }
        // Exact products: no fraction, on both sides.
        assert_eq!(exp2_reduce(false, 3, 1 << 63, 63), (3, 0));
        assert_eq!(exp2_reduce(true, 3, 1 << 63, 63), (-3, 0));
        assert_eq!(exp2_reduce(true, 3, 1 << 63, 64), (-2, 1 << 63));
        assert_eq!(exp2_reduce(false, 3, 1 << 63, 64), (1, 1 << 63));
        assert_eq!(exp2_reduce(false, 0, u64::MAX, 93), (0, 0));
        assert_eq!(exp2_reduce(true, 0, u64::MAX, 93), (0, 0));
    }

    #[test]
    fn round_table() {
        use Rounding::*;
        const M: [Rounding; 6] = [
            Floor,
            Ceil,
            Trunc,
            NearestTiesAway,
            NearestTiesEven,
            NearestTiesUp,
        ];
        // Exact exponents: (k, scale, [Floor, Ceil, Trunc, Away, Even, Up]).
        let rows: [(i64, u32, [Option<i32>; 6]); 10] = [
            (0, 1, [Some(1); 6]),
            (3, 5, [Some(40); 6]),
            (
                -1,
                5,
                [Some(2), Some(3), Some(2), Some(3), Some(2), Some(3)],
            ), // 2.5
            (
                -1,
                7,
                [Some(3), Some(4), Some(3), Some(4), Some(4), Some(4)],
            ), // 3.5
            (
                -2,
                5,
                [Some(1), Some(2), Some(1), Some(1), Some(1), Some(1)],
            ), // 1.25
            (
                -2,
                7,
                [Some(1), Some(2), Some(1), Some(2), Some(2), Some(2)],
            ), // 1.75
            (
                -64,
                1,
                [Some(0), Some(1), Some(0), Some(0), Some(0), Some(0)],
            ),
            (
                -65,
                1 << 30,
                [Some(0), Some(1), Some(0), Some(0), Some(0), Some(0)],
            ),
            (30, 1, [Some(1 << 30); 6]),
            (31, 1, [None; 6]),
        ];
        for (k, scale, want) in rows {
            for (mode, w) in M.into_iter().zip(want) {
                assert_eq!(
                    exp2_round(k, 0, scale, true, mode),
                    w,
                    "2^{k} * {scale} {mode:?}"
                );
            }
        }
        for mode in M {
            assert_eq!(exp2_round(32, 0, 1, false, mode), None);
            assert_eq!(exp2_round(i64::MAX, 5, 1, false, mode), None);
            assert_eq!(
                exp2_round(i64::MIN, 5, 1, false, mode),
                Some((mode == Ceil) as i32)
            );
        }
        // Inexact: the directed modes step outward by the error bound.
        // 2^31 * (1 - tiny) with scale 1: Floor gives MAX, the others overflow.
        assert_eq!(exp2_round(30, u64::MAX, 1, false, Floor), Some(i32::MAX));
        assert_eq!(exp2_round(30, u64::MAX, 1, false, Ceil), None);
        assert_eq!(exp2_round(30, u64::MAX, 1, false, NearestTiesEven), None);
        // An inexact exponent whose approximation is exactly 8 * 2^20:
        // Floor steps below it, Ceil above, nearest keeps it.
        assert_eq!(exp2_round(3, 0, 1 << 20, false, Floor), Some((8 << 20) - 1));
        assert_eq!(exp2_round(3, 0, 1 << 20, false, Trunc), Some((8 << 20) - 1));
        assert_eq!(exp2_round(3, 0, 1 << 20, false, Ceil), Some((8 << 20) + 1));
        assert_eq!(
            exp2_round(3, 0, 1 << 20, false, NearestTiesAway),
            Some(8 << 20)
        );
    }
}
