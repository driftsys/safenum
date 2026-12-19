//! Powers on the 64-bit types: the method of `pow.rs` on integers twice as
//! wide. An exact path when the result is a fraction that the 128-bit
//! rounded division takes, and elsewhere `2^(y log2 x)` with a logarithm
//! that keeps its relative precision beside one, rounded by the kernel of
//! the 64-bit exponentials. See `docs/math/wide-pow.md` for the derivation
//! of the bound.

use crate::Rounding;
use crate::convert::{at, div_round_wide_run};
use crate::exp64::{INV_POW10, POW10, exp2_magnitude};
use crate::int128::fit_i64;
use crate::log64::{LOG2_INV1, LOG2_INV2, LOG2_TABLE1, LOG2_TABLE2};
use crate::pow::{pow_u64, root, scale_root};
use crate::wide::U128;

/// The value `hi * 2^64 + lo`.
const fn w(hi: u64, lo: u64) -> U128 {
    U128 { hi, lo }
}

const ZERO: U128 = w(0, 0);

/// One, in the units of 2^-126 of the logarithm.
const ONE: U128 = w(1 << 62, 0);

/// `round(2^126 / (n ln 2))` for `n` in `1..=5`: the magnitudes of the first
/// Taylor coefficients of `log2(1 + r)`, whose signs alternate.
const SERIES_HEAD: [U128; 5] = [
    w(0x5c551d94ae0bf85d, 0xdf43ff68348e9f44),
    w(0x2e2a8eca5705fc2e, 0xefa1ffb41a474fa2),
    w(0x1ec709dc3a03fd74, 0x9fc15522bc2f8a6c),
    w(0x171547652b82fe17, 0x77d0ffda0d23a7d1),
    w(0x12776c50ef9bfe79, 0x2ca73314d74fb974),
];

/// `round(2^62 / (n ln 2))` for `n` in `6..=11`: the next six.
const SERIES_TAIL: [u64; 6] = [
    0x0f6384ee1d01feba,
    0x0d30bb153d6f6ca0,
    0x0b8aa3b295c17f0c,
    0x0a42589ebe01547c,
    0x093bb62877cdff3d,
    0x0864d424ca011694,
];

/// `log2(10^d)` for `d` in `0..=18`, as its integer part and its fraction
/// in units of 2^-126, rounded to nearest.
const LOG2_POW10: [(u64, U128); 19] = [
    (0, w(0x0000000000000000, 0x0000000000000000)),
    (3, w(0x149a784bcd1b8afe, 0x492bf6ff4dafdb4d)),
    (6, w(0x2934f0979a3715fc, 0x9257edfe9b5fb69a)),
    (9, w(0x3dcf68e36752a0fa, 0xdb83e4fde90f91e7)),
    (13, w(0x1269e12f346e2bf9, 0x24afdbfd36bf6d33)),
    (16, w(0x2704597b0189b6f7, 0x6ddbd2fc846f4880)),
    (19, w(0x3b9ed1c6cea541f5, 0xb707c9fbd21f23cd)),
    (23, w(0x10394a129bc0ccf4, 0x0033c0fb1fceff1a)),
    (26, w(0x24d3c25e68dc57f2, 0x495fb7fa6d7eda67)),
    (29, w(0x396e3aaa35f7e2f0, 0x928baef9bb2eb5b4)),
    (33, w(0x0e08b2f603136dee, 0xdbb7a5f908de9100)),
    (36, w(0x22a32b41d02ef8ed, 0x24e39cf8568e6c4d)),
    (39, w(0x373da38d9d4a83eb, 0x6e0f93f7a43e479a)),
    (43, w(0x0bd81bd96a660ee9, 0xb73b8af6f1ee22e7)),
    (46, w(0x20729425378199e8, 0x006781f63f9dfe34)),
    (49, w(0x350d0c71049d24e6, 0x499378f58d4dd981)),
    (53, w(0x09a784bcd1b8afe4, 0x92bf6ff4dafdb4ce)),
    (56, w(0x1e41fd089ed43ae2, 0xdbeb66f428ad901a)),
    (59, w(0x32dc75546befc5e1, 0x25175df3765d6b67)),
];

/// The scale of a format, with what the two paths read of it.
#[derive(Clone, Copy)]
pub(crate) struct Scale {
    /// The scale itself: `2^f` or `10^d`, below 2^63.
    value: u64,
    /// The power of two in the scale.
    twos: u32,
    /// The power of five in the scale.
    fives: u32,
    /// `floor(log2(value))`.
    log_int: u64,
    /// The fraction of `log2(value)`, in units of 2^-126.
    log_frac: U128,
    /// `1 / value` is `inv / 2^inv_shift`, with `inv` in `[2^127, 2^128)`.
    inv: U128,
    /// See `inv`.
    inv_shift: u32,
}

/// The scale `2^f`, for `f` in `0..=62`.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "f is at most 62, by the check of the type"
)]
pub(crate) const fn fx_scale(f: u32) -> Scale {
    Scale {
        value: 1 << f,
        twos: f,
        fives: 0,
        log_int: f as u64,
        log_frac: ZERO,
        inv: w(1 << 63, 0),
        inv_shift: 127 + f,
    }
}

/// The scale `10^d`, for `d` in `0..=18`.
pub(crate) const fn dec_scale(d: usize) -> Option<Scale> {
    let (Some(value), Some((log_int, log_frac)), Some((inv, inv_shift))) =
        (at(&POW10, d), at(&LOG2_POW10, d), at(&INV_POW10, d))
    else {
        return None;
    };
    #[expect(
        clippy::cast_possible_truncation,
        reason = "d has just indexed tables of nineteen entries"
    )]
    let digits = d as u32;
    Some(Scale {
        value,
        twos: digits,
        fives: digits,
        log_int,
        log_frac,
        inv,
        inv_shift,
    })
}

/// The inverse of five modulo 2^64: `5 * INV5 = 2^66 + 1`.
const INV5: u64 = 0xcccc_cccc_cccc_cccd;

/// `x / 5` when `x` is a multiple of five.
///
/// The product by the inverse of five modulo 2^64 is the quotient of a
/// multiple, at most `floor((2^64 - 1) / 5)`; the products of the other
/// values are the rest of the range, the multiplication being a bijection.
/// No division: a 32-bit target divides a `u64` in software, by a constant
/// too.
const fn fifth(x: u64) -> Option<u64> {
    let q = x.wrapping_mul(INV5);
    if q <= u64::MAX / 5 { Some(q) } else { None }
}

/// `v / scale` in lowest terms: `(v / g, scale / g)` for `g` their greatest
/// common divisor (`(0, 1)` for `v = 0`).
///
/// The scale is `2^twos * 5^fives`, so `g` takes from `v` its factors two
/// and five, each up to the exponent of the scale: a shift and exact
/// divisions by five, and the scale keeps the others.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "the count of zeros is at most the power of two of the scale, itself at most 62; k > 0 where it is reduced; den divides the scale, below 2^63"
)]
const fn lowest(v: u64, scale: Scale) -> (u64, u64) {
    if v == 0 {
        // Every factor of the scale divides zero. Leaving here, each exact
        // division below makes the numerator smaller.
        return (0, 1);
    }
    // The lowest set bit of v, capped at the power of two of the scale.
    let twos = (v | (1u64 << scale.twos)).trailing_zeros();
    let mut num = v >> twos;
    let mut den = 1u64 << (scale.twos - twos);
    // The fives of the scale that v does not take.
    let mut k = scale.fives;
    while k > 0 {
        let Some(q) = fifth(num) else {
            break;
        };
        num = q;
        k -= 1;
    }
    while k > 0 {
        den *= 5;
        k -= 1;
    }
    (num, den)
}

/// `v / scale` in lowest terms, for `v` that is not zero: the numerator,
/// and the powers of two and of five that the scale keeps, whose product is
/// the denominator.
///
/// This is [`lowest`] with the denominator left as its two exponents, from
/// which [`scale_root`] reads a root without a search.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "the count of zeros is at most the power of two of the scale, itself at most 62; k > 0 where it is reduced"
)]
pub(crate) const fn reduced(v: u64, scale: Scale) -> (u64, u32, u32) {
    // The lowest set bit of v, capped at the power of two of the scale.
    let twos = (v | (1u64 << scale.twos)).trailing_zeros();
    let mut num = v >> twos;
    // The fives of the scale that v does not take.
    let mut k = scale.fives;
    while k > 0 {
        let Some(q) = fifth(num) else {
            break;
        };
        num = q;
        k -= 1;
    }
    (num, scale.twos - twos, k)
}

/// `base^e` when it fits in 64 bits, for `e >= 1`.
const fn power(base: u64, e: u64) -> Option<u64> {
    if base <= 1 {
        return Some(base);
    }
    if e >= 64 {
        // At least 2^64.
        return None;
    }
    #[expect(clippy::cast_possible_truncation, reason = "e is below 64")]
    pow_u64(base, e as u32)
}

/// `base^e` when it is below 2^128, for `e >= 1`.
pub(crate) const fn power_wide(base: u64, e: u64) -> Option<U128> {
    if base <= 1 {
        return Some(w(0, base));
    }
    // base^e = h * h * base^(e mod 2) with h = base^(e / 2), which is
    // below 2^64 whenever the power is below 2^128. For e = 1, h = 1.
    let half = e >> 1;
    let h = if half == 0 {
        1
    } else {
        match power(base, half) {
            Some(h) => h,
            None => return None,
        }
    };
    let square = U128::mul(h, h);
    if e & 1 == 0 {
        Some(square)
    } else {
        times(square, base)
    }
}

/// `x * m` when it is below 2^128.
pub(crate) const fn times(x: U128, m: u64) -> Option<U128> {
    let low = U128::mul(x.lo, m);
    let high = U128::mul(x.hi, m);
    if high.hi != 0 {
        return None;
    }
    match high.lo.checked_add(low.hi) {
        Some(top) => Some(w(top, low.lo)),
        None => None,
    }
}

/// `scale * (u / v)^e` rounded per `mode`, for `u` and `v` at least one
/// with no common factor and `e >= 1`, when the fraction, reduced, has a
/// numerator below 2^127 and a denominator of at most 2^63: `Some(None)`
/// if the rounded value does not fit, and `None` if the fraction is not
/// that small. The factors two and five of `v^e` are reduced against the
/// scale by their exponents, so `v^e` itself is never formed.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "v is not zero: at most 63 trailing zeros; k > 0 in the loop; the shifts are tested to be at most 63, or are an exponent of the scale, at most 62; mult divides the scale, below 2^63; 0 <= num < 2^127 after its test: its opposite fits"
)]
pub(crate) const fn exact(
    u: u64,
    v: u64,
    e: u64,
    negative: bool,
    scale: Scale,
    mode: Rounding,
) -> Option<Option<i64>> {
    // v = 2^a * 5^b * rest, where b counts at most the fives of the scale.
    let a = v.trailing_zeros();
    let mut rest = v >> a;
    let mut b = 0u32;
    let mut k = scale.fives;
    while k > 0 {
        k -= 1;
        let Some(q) = fifth(rest) else {
            break;
        };
        rest = q;
        b += 1;
    }
    // v^e = 2^(a e) * 5^(b e) * rest^e against scale = 2^twos * 5^fives:
    // each prime stays on one side only. When b stopped at the fives of
    // the scale, b e is at least that count and the scale keeps none.
    let (ae, be) = ((a as u64).saturating_mul(e), (b as u64).saturating_mul(e));
    let (twos, fives) = (scale.twos as u64, scale.fives as u64);
    let den_twos = ae.saturating_sub(twos);
    if den_twos > 63 {
        return None;
    }
    let den = match (power(5, be.saturating_sub(fives)), power(rest, e)) {
        (Some(x), Some(y)) => match x.checked_mul(y) {
            Some(odd) if odd <= (1 << 63) >> den_twos => odd << den_twos,
            _ => return None,
        },
        _ => return None,
    };
    // The part of the scale that is left: at most 5^18 * 2^62.
    let Some(fives_left) = power(5, fives.saturating_sub(be)) else {
        return None;
    };
    let mult = fives_left << twos.saturating_sub(ae);
    let num = match power_wide(u, e) {
        Some(x) => match times(x, mult) {
            Some(n) if n.hi >> 63 == 0 => n,
            _ => return None,
        },
        None => return None,
    };
    let num = (((num.hi as u128) << 64) | num.lo as u128).cast_signed();
    let num = if negative { -num } else { num };
    Some(fit_i64(div_round_wide_run(num, den, mode)))
}

/// The number of leading zero bits of `x`: 128 for zero.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "a count of leading zeros is at most 64"
)]
const fn leading_zeros(x: U128) -> u32 {
    if x.hi != 0 {
        x.hi.leading_zeros()
    } else {
        64 + x.lo.leading_zeros()
    }
}

/// `|log2(1 + r) / r| * 2^126` for `r = ±frac / 2^128`, with `frac` below
/// 2^-10.9 of 2^128: the Taylor series to the degree eleven, by Horner's
/// rule on magnitudes. Each term is subtracted for a positive `r` and
/// added for a negative one. The early returns are unreachable.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "n > 0 in each loop; each product is a coefficient times r < 2^-10: at least 1000 times smaller than the coefficient it is taken from, and the sums stay below twice the first coefficient"
)]
const fn series(frac: U128, negative: bool) -> U128 {
    // The terms of degree 6 to 11 are below 2^-54 of the result together:
    // their factor is computed on 64 bits, in units of 2^-62.
    let mut q = 0u64;
    let mut n = SERIES_TAIL.len();
    while n > 0 {
        n -= 1;
        let Some(c) = at(&SERIES_TAIL, n) else {
            return ZERO;
        };
        let t = U128::mul(q, frac.hi).hi;
        q = if negative { c + t } else { c - t };
    }
    // The same factor in units of 2^-126, then the terms of degree 5 to 1.
    let mut h = w(q, 0);
    let mut n = SERIES_HEAD.len();
    while n > 0 {
        n -= 1;
        let Some(c) = at(&SERIES_HEAD, n) else {
            return ZERO;
        };
        let t = h.mul_high(frac);
        h = if negative { c.add(t) } else { c.sub(t) };
    }
    h
}

/// `log2(a / scale)` for `a` in `1..=2^63`, as its sign (`true` for a
/// negative logarithm) and its magnitude `mant / 2^shift`, with `mant` in
/// `[2^127, 2^128)`: a relative error below 2^-109. Zero for `a = scale`,
/// which no caller passes, as a zero mantissa.
pub(crate) const fn log2_ratio(a: u64, scale: Scale) -> (bool, U128, u32) {
    let d = a.abs_diff(scale.value);
    if d == 0 {
        return (false, ZERO, 128);
    }
    if d < scale.value >> 14 {
        beside_one(d, a < scale.value, scale)
    } else {
        away_from_one(a, scale)
    }
}

/// [`log2_ratio`] for `a = scale ± d` with `0 < d < scale / 2^14`: the
/// series in `r = ±d / scale`, whose first term gives the relative
/// precision.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "d is not zero: at most 63 leading zeros; the high half of a product is at most 2^64 - 2, and a product by a mantissa below 2^128 stays below 2^128 with the carry; inv_shift >= 127 and r < 2^-14 give shift >= 141; the product is at least 2^125, so at most 2 leading zeros"
)]
const fn beside_one(d: u64, below: bool, scale: Scale) -> (bool, U128, u32) {
    // |r| = d / scale = prod / 2^shift, with prod in [2^126, 2^128): the
    // high 128 bits of the product of d, its leading bit at the top, and
    // the inverse of the scale.
    let lz = d.leading_zeros();
    let dn = d << lz;
    let prod = U128::mul(dn, scale.inv.hi).add(w(0, U128::mul(dn, scale.inv.lo).hi));
    let shift = scale.inv_shift + lz - 64;
    // The same as a fraction of 2^128, for the series.
    let frac = prod.shr(shift - 128);
    let h = series(frac, below);
    // log2(1 + r) = r * (h / 2^126).
    let m = prod.mul_high(h);
    let lz = leading_zeros(m);
    (below, m.shl(lz), shift - 2 + lz)
}

/// [`log2_ratio`] away from one: `log2(a)` from two tables and the series,
/// less the logarithm of the scale. The early returns are unreachable:
/// every index is in range.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "a is not zero; p is below 2^81, so its high limb is below 2^17 and the product by d, below 2^17, fits; j is at most 64 by the choice of the first table; the integer parts are at most 63; a borrow is taken from an integer part that is at least one; a count of leading zeros is at most 128"
)]
const fn away_from_one(a: u64, scale: Scale) -> (bool, U128, u32) {
    // a = 2^e * m with m in [1, 2), and m * 2^63.
    let lz = a.leading_zeros();
    let e = (63 - lz) as u64;
    let m = a << lz;
    // The five bits after its leading one.
    let i = ((m >> 58) & 31) as usize;
    let (Some(c), Some(t1)) = (at(&LOG2_INV1, i), at(&LOG2_TABLE1, i)) else {
        return (false, ZERO, 128);
    };
    // m * c = (1 + r1) * 2^79, exactly, with 0 <= r1 < 1/32 + 2^-15.
    let p = U128::mul(m, c as u64);
    // The eleven bits after the leading one of 1 + r1, then one more
    // exact product: p * d = (1 + r) * 2^95, with 0 <= r < 2^-10.9.
    #[expect(
        clippy::cast_possible_truncation,
        reason = "p is below 2^81: the difference is below 2^13"
    )]
    let j = (p.shr(68).lo - (1 << 11)) as usize;
    let (Some(d), Some(t2)) = (at(&LOG2_INV2, j), at(&LOG2_TABLE2, j)) else {
        return (false, ZERO, 128);
    };
    let x = w(p.hi * d as u64, 0).add(U128::mul(p.lo, d as u64));
    // r as a fraction of 2^128: the shift is modulo 2^128, and drops the
    // leading one of 1 + r.
    let r = x.shl(33);
    // log2(m) in units of 2^-126: three terms that are not negative.
    let frac = t1.add(t2).add(series(r, false).mul_high(r));
    // log2(a) - log2(scale), as a sign, an integer and a fraction.
    let above = e > scale.log_int || (e == scale.log_int && !frac.lt(scale.log_frac));
    let ((hi_int, hi_frac), (lo_int, lo_frac)) = if above {
        ((e, frac), (scale.log_int, scale.log_frac))
    } else {
        ((scale.log_int, scale.log_frac), (e, frac))
    };
    let (int, frac) = if hi_frac.lt(lo_frac) {
        (hi_int - lo_int - 1, hi_frac.add(ONE).sub(lo_frac))
    } else {
        (hi_int - lo_int, hi_frac.sub(lo_frac))
    };
    if int == 0 {
        let lz = leading_zeros(frac);
        (!above, frac.shl(lz), 126 + lz)
    } else {
        // In units of 2^-121: below 2^127, and the five bits dropped are
        // below 2^-121 of a value that is at least one.
        let v = w(int << 57, 0).add(frac.shr(5));
        let lz = leading_zeros(v);
        (!above, v.shl(lz), 121 + lz)
    }
}

/// Split `t = ±mag * mant / 2^shift` into `floor(t)` and the fraction of
/// `t` as a multiple of 2^-128, truncated, for `shift >= 64`. An integer
/// part above 1000 in magnitude is returned as ±1000: the result is then
/// out of range on one side or the other. For a negative `t` the fraction
/// is one unit short when the product is an exact multiple of 2^-128; the
/// error bound counts it.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "the high half of a 64-bit product is at most 2^64 - 2, so the carry fits; each shift count is taken in the branch where it is in range; whole <= 1000"
)]
pub(crate) const fn exponent(negative: bool, mag: u64, mant: U128, shift: u32) -> (i64, U128) {
    // The product, below 2^192, as three limbs p2, p1, p0.
    let a = U128::mul(mag, mant.hi);
    let b = U128::mul(mag, mant.lo);
    let (p1, carry) = a.lo.overflowing_add(b.hi);
    let p2 = a.hi + carry as u64;
    let low = w(p1, b.lo);
    let high = w(p2, p1);
    let int = high.shr(shift - 64);
    // Bits shift - 128 and above of the product, modulo 2^128.
    let frac = if shift >= 192 {
        high.shr(shift - 192)
    } else if shift > 128 {
        // The two parts have no bit in common.
        let s = shift - 128;
        low.shr(s).add(w(p2, 0).shl(64 - s))
    } else {
        low.shl(128 - shift)
    };
    if int.hi != 0 || int.lo > 1000 {
        return (if negative { -1000 } else { 1000 }, frac);
    }
    let whole = int.lo.cast_signed();
    if negative {
        // -(int + f) = -(int + 1) + (1 - f).
        (-whole - 1, w(!frac.hi, !frac.lo))
    } else {
        (whole, frac)
    }
}

/// `|x|^(±e)` in steps of the format, with the sign of an odd power of a
/// negative `x`, for `x = raw / scale` and the integer `e`.
const fn powi(raw: i64, e: u64, positive: bool, scale: Scale, mode: Rounding) -> Option<i64> {
    if e == 0 {
        // x^0 = 1, for zero too.
        // The scale is below 2^63.
        return Some(scale.value.cast_signed());
    }
    if raw == 0 {
        return if positive { Some(0) } else { None };
    }
    let a = raw.unsigned_abs();
    let negative = raw.is_negative() && e & 1 == 1;
    // x = p / q in lowest terms, and |x|^n = (u / v)^e.
    let (p, q) = lowest(a, scale);
    let (u, v) = if positive { (p, q) } else { (q, p) };
    if let Some(r) = exact(u, v, e, negative, scale, mode) {
        return r;
    }
    // Neither a value of the format nor halfway between two, or out of
    // range.
    let (below_one, mant, shift) = log2_ratio(a, scale);
    let (k, frac) = exponent(below_one == positive, e, mant, shift);
    // The magnitude, rounded the other way for a negative result. (A tie
    // cannot reach this path, so the nearest modes need no mirror.)
    let mode = match (negative, mode) {
        (true, Rounding::Floor) => Rounding::Ceil,
        (true, Rounding::Ceil) => Rounding::Floor,
        (_, m) => m,
    };
    let Some(magnitude) = exp2_magnitude(k, frac, scale.value, false, mode) else {
        return None;
    };
    if negative {
        // At most 2^63: the bits of the opposite, i64::MIN for 2^63.
        Some(magnitude.wrapping_neg().cast_signed())
    } else if magnitude <= i64::MAX.cast_unsigned() {
        Some(magnitude.cast_signed())
    } else {
        None
    }
}

/// `x^y` in steps of the format, for `x = raw / scale` and
/// `y = exp / scale`.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "the shift of a logarithm is at least 121 and that of the inverse of a scale at least 127"
)]
const fn pow(raw: i64, exp: i64, scale: Scale, mode: Rounding) -> Option<i64> {
    // |y| = e / b in lowest terms.
    let ya = exp.unsigned_abs();
    let (e, b) = lowest(ya, scale);
    let positive = !exp.is_negative();
    if b == 1 {
        // An integer exponent, zero included.
        return powi(raw, e, positive, scale, mode);
    }
    if raw == 0 {
        return if positive { Some(0) } else { None };
    }
    if raw.is_negative() {
        // No real power of a negative number for a fractional exponent.
        return None;
    }
    // x = p / q in lowest terms. x^y is rational only when p and q are
    // b-th powers, and is then (s / t)^(+-e). The root of q, a product of
    // powers of two and five, is read from its exponents; that of p is
    // looked for only when q has one.
    let a = raw.unsigned_abs();
    let (p, twos, fives) = reduced(a, scale);
    if let Some(t) = scale_root(twos, fives, b)
        && let Some(s) = root(p, b)
    {
        let (u, v) = if positive { (s, t) } else { (t, s) };
        if let Some(r) = exact(u, v, e, false, scale, mode) {
            return r;
        }
    }
    // Irrational, or a fraction in lowest terms that is neither a value of
    // the format nor halfway between two, or out of range.
    let (below_one, mant, shift) = log2_ratio(a, scale);
    // log2(x) / scale, then times |exp|.
    let mant = mant.mul_high(scale.inv);
    let shift = shift + scale.inv_shift - 128;
    let (k, frac) = exponent(below_one == positive, ya, mant, shift);
    match exp2_magnitude(k, frac, scale.value, false, mode) {
        Some(v) if v <= i64::MAX.cast_unsigned() => Some(v.cast_signed()),
        _ => None,
    }
}

/// `x^n` for `x = raw / 2^f`, as a raw value of the same format.
pub(crate) const fn fx_powi(raw: i64, n: i32, f: u32, mode: Rounding) -> Option<i64> {
    powi(
        raw,
        n.unsigned_abs() as u64,
        !n.is_negative(),
        fx_scale(f),
        mode,
    )
}

/// `x^n` for `x = raw / 10^d`.
pub(crate) const fn dec_powi(raw: i64, n: i32, d: usize, mode: Rounding) -> Option<i64> {
    match dec_scale(d) {
        Some(scale) => powi(raw, n.unsigned_abs() as u64, !n.is_negative(), scale, mode),
        None => None,
    }
}

/// `x^y` for `x = raw / 2^f` and `y = exp / 2^f`.
pub(crate) const fn fx_pow(raw: i64, exp: i64, f: u32, mode: Rounding) -> Option<i64> {
    pow(raw, exp, fx_scale(f), mode)
}

/// `x^y` for `x = raw / 10^d` and `y = exp / 10^d`.
pub(crate) const fn dec_pow(raw: i64, exp: i64, d: usize, mode: Rounding) -> Option<i64> {
    match dec_scale(d) {
        Some(scale) => pow(raw, exp, scale, mode),
        None => None,
    }
}

#[cfg(test)]
#[allow(
    clippy::indexing_slicing,
    reason = "test code: an index out of range fails the test"
)]
mod tests {
    use super::*;
    use crate::big::{Base, Big, FRAC, inv_ln, ln_int, ln10, round_at};
    use std::cmp::Ordering;

    const MODES: [Rounding; 6] = [
        Rounding::Floor,
        Rounding::Ceil,
        Rounding::Trunc,
        Rounding::NearestTiesAway,
        Rounding::NearestTiesEven,
        Rounding::NearestTiesUp,
    ];

    /// The scale `10^d`.
    fn dec(d: usize) -> Scale {
        let (log_int, log_frac) = LOG2_POW10[d];
        let (inv, inv_shift) = INV_POW10[d];
        let scale = Scale {
            value: POW10[d],
            twos: d as u32,
            fives: d as u32,
            log_int,
            log_frac,
            inv,
            inv_shift,
        };
        // The same as the one the functions use.
        let used = dec_scale(d);
        assert!(used.is_some_and(|u| u.value == scale.value
            && u.twos == scale.twos
            && u.fives == scale.fives
            && u.log_int == log_int
            && u.log_frac == log_frac
            && u.inv == inv
            && u.inv_shift == inv_shift));
        scale
    }

    fn wide(v: u128) -> U128 {
        w((v >> 64) as u64, v as u64)
    }

    fn big(x: U128) -> Big {
        Big(std::vec![x.lo, x.hi]).shl(0)
    }

    fn next(state: &mut u64) -> u64 {
        *state ^= *state << 13;
        *state ^= *state >> 7;
        *state ^= *state << 17;
        *state
    }

    /// Every scale of both types, with its name.
    fn scales() -> std::vec::Vec<(std::string::String, Scale)> {
        let mut all = std::vec::Vec::new();
        for f in 0..=62 {
            all.push((std::format!("Fx64<{f}>"), fx_scale(f)));
        }
        for d in 0..=18 {
            all.push((std::format!("Dec64<{d}>"), dec(d)));
        }
        all
    }

    #[test]
    fn tables_are_the_documented_values() {
        let inv = inv_ln(Base::Two);
        for n in 1..=5u64 {
            let q = round_at(&inv.div_u64(n), 126);
            assert_eq!(SERIES_HEAD[n as usize - 1], wide(q), "HEAD {n}");
        }
        for n in 6..=11u64 {
            let q = round_at(&inv.div_u64(n), 62);
            assert_eq!(SERIES_TAIL[n as usize - 6] as u128, q, "TAIL {n}");
        }
        let log2_10 = ln10().mul_real(&inv);
        for d in 0..=18u64 {
            let log = log2_10.mul_u64(d);
            let int = log.shr(FRAC).low_u128() as u64;
            let frac = round_at(&log.sub(&Big::real(int)), 126);
            assert_eq!(LOG2_POW10[d as usize], (int, wide(frac)), "LOG2_POW10 {d}");
            assert_eq!(int, 10u64.pow(d as u32).ilog2() as u64);
        }
        assert_eq!(ONE, wide(1 << 126));
    }

    #[test]
    fn scales_are_consistent() {
        for (name, s) in scales() {
            assert!(s.value < 1 << 63, "{name}");
            assert_eq!(s.log_int, s.value.ilog2() as u64, "{name}");
            // inv / 2^inv_shift is 1 / value, to the last bit of inv.
            assert!(s.inv.hi >> 63 == 1, "{name}");
            let product = big(s.inv).mul_u64(s.value);
            let one = Big::from_u64(1).shl(s.inv_shift);
            assert!(
                product.abs_diff(&one).cmp(&Big::from_u64(s.value)) != Ordering::Greater,
                "{name}"
            );
            if s.fives == 0 {
                assert_eq!(s.value, 1 << s.twos, "{name}");
                assert_eq!(s.log_frac, ZERO, "{name}");
            } else {
                assert_eq!(s.value, 10u64.pow(s.twos), "{name}");
                assert_eq!(s.twos, s.fives, "{name}");
            }
        }
        assert!(dec_scale(19).is_none());
    }

    /// `|log2(a / scale)|` as a fixed-point real.
    fn log2_ratio_real(a: u64, scale: u64) -> Big {
        ln_int(a)
            .abs_diff(&ln_int(scale))
            .mul_real(&inv_ln(Base::Two))
    }

    /// The number of bits to which `log2_ratio` is right: the largest `k`
    /// with a relative error of at most 2^-k, capped at 140. Checks the
    /// sign and the form of the result on the way.
    fn ratio_bits(a: u64, s: Scale) -> u32 {
        let (negative, mant, shift) = log2_ratio(a, s);
        assert_eq!(negative, a < s.value, "sign of log2({a} / {})", s.value);
        assert!(mant.hi >> 63 == 1, "mantissa of log2({a} / {})", s.value);
        assert!((121..=FRAC).contains(&shift));
        let got = big(mant).shl(FRAC - shift);
        let want = log2_ratio_real(a, s.value);
        let err = got.abs_diff(&want);
        let mut k = 0;
        while k < 140 && err.shl(k + 1).cmp(&want) != Ordering::Greater {
            k += 1;
        }
        k
    }

    /// The arguments at which the logarithm is measured, for one scale.
    fn ratio_samples(s: Scale, state: &mut u64) -> std::vec::Vec<u64> {
        let v = s.value;
        let mut all = std::vec![1, 2, 3, 5, 7, 10, 1 << 62, (1 << 63) - 1, 1 << 63];
        // Beside one, on both sides, and around the change of method.
        let edge = v >> 14;
        for d in [
            1,
            2,
            3,
            7,
            edge / 1000,
            edge / 2,
            edge.saturating_sub(2),
            edge.saturating_sub(1),
            edge,
            edge + 1,
            edge + 2,
            v >> 11,
            v >> 6,
            v / 3,
        ] {
            all.push(v.saturating_sub(d));
            all.push(v.saturating_add(d));
        }
        // Both ends of each interval of the first table, at two exponents.
        for e in [20, 62] {
            for i in 0..32u64 {
                let lo = (32 + i) << (e - 5);
                all.extend([lo, lo + 1, lo + (1 << (e - 5)) - 1]);
            }
        }
        for _ in 0..200 {
            let x = next(state);
            all.push((x >> 1) >> (x % 63));
            // Beside one, at every distance.
            let d = ((next(state) >> 1) % v.max(2)) >> (x % 62);
            all.push(v.saturating_sub(d));
            all.push(v.saturating_add(d));
        }
        all.retain(|&a| a != 0 && a != v && a <= 1 << 63);
        all
    }

    #[test]
    fn logarithm_is_within_its_derived_bound() {
        // Derived in docs/math/wide-pow.md: a relative error below 2^-109.
        let mut state = 0x9e37_79b9_7f4a_7c15u64;
        let mut worst = 140;
        for (name, s) in scales() {
            for a in ratio_samples(s, &mut state) {
                let bits = ratio_bits(a, s);
                assert!(
                    bits >= 109,
                    "{name}: log2({a} / {}) has {bits} bits",
                    s.value
                );
                worst = worst.min(bits);
            }
        }
        // The measured worst case recorded in the book.
        assert_eq!(worst, 110, "measured");
    }

    #[test]
    fn leading_zeros_of_two_limbs() {
        assert_eq!(leading_zeros(ZERO), 128);
        assert_eq!(leading_zeros(w(0, 1)), 127);
        assert_eq!(leading_zeros(w(0, 1 << 63)), 64);
        assert_eq!(leading_zeros(w(1, 0)), 63);
        assert_eq!(leading_zeros(w(1, u64::MAX)), 63);
        assert_eq!(leading_zeros(w(1 << 63, 0)), 0);
    }

    /// The series beside one is taken strictly below the distance
    /// `scale / 2^14`, and the tables from it on.
    #[test]
    fn change_of_method() {
        for s in [fx_scale(32), fx_scale(62), dec(9), dec(18)] {
            let edge = s.value >> 14;
            for a in [s.value + edge, s.value - edge] {
                assert_eq!(log2_ratio(a, s), away_from_one(a, s));
                // The two methods differ there, within the bound.
                let below = a < s.value;
                assert_ne!(away_from_one(a, s), beside_one(edge, below, s));
            }
            for (a, below) in [(s.value + edge - 1, false), (s.value - edge + 1, true)] {
                assert_eq!(log2_ratio(a, s), beside_one(edge - 1, below, s));
            }
        }
    }

    #[test]
    fn logarithm_of_the_scale_is_zero() {
        for (name, s) in scales() {
            assert_eq!(log2_ratio(s.value, s), (false, ZERO, 128), "{name}");
        }
    }
    #[test]
    fn exponent_is_split_into_integer_and_fraction() {
        // 3 * 1.5 = 4.5 and its opposite, with the binary point at 127.
        let mant = wide(3 << 126);
        assert_eq!(exponent(false, 3, mant, 127), (4, wide(1 << 127)));
        assert_eq!(exponent(true, 3, mant, 127), (-5, wide((1 << 127) - 1)));
        // An integer: the fraction of its opposite is one unit short of one.
        assert_eq!(exponent(false, 3, wide(1 << 127), 127), (3, ZERO));
        assert_eq!(
            exponent(true, 3, wide(1 << 127), 127),
            (-4, wide(u128::MAX))
        );
        // Zero.
        assert_eq!(exponent(false, 0, mant, 127), (0, ZERO));
        // Out of range: clamped, on the side of the sign.
        let top = wide(u128::MAX);
        assert_eq!(exponent(false, 1001, wide(1 << 127), 127).0, 1000);
        assert_eq!(exponent(false, 1000, wide(1 << 127), 127).0, 1000);
        assert_eq!(exponent(true, 1000, wide(1 << 127), 127).0, -1001);
        assert_eq!(exponent(true, 1001, wide(1 << 127), 127).0, -1000);
        assert_eq!(exponent(false, u64::MAX, top, 64).0, 1000);
        assert_eq!(exponent(true, u64::MAX, top, 122).0, -1000);
        // Every position of the binary point, against the product on big
        // integers.
        let mut state = 0x2545_f491_4f6c_dd1du64;
        for shift in 64..=330u32 {
            for round in 0..6 {
                let mag = match round {
                    0 => u64::MAX,
                    1 => 1,
                    _ => next(&mut state) >> (next(&mut state) % 64),
                };
                let mant = match round {
                    0 => top,
                    1 => wide(1 << 127),
                    _ => w(next(&mut state) | 1 << 63, next(&mut state)),
                };
                let product = big(mant).mul_u64(mag);
                let int = product.shr(shift);
                let frac = if shift >= 128 {
                    product.shr(shift - 128).low_u128()
                } else {
                    product.shl(128 - shift).low_u128()
                };
                let (k, f) = exponent(false, mag, mant, shift);
                let whole = if int.cmp(&Big::from_u64(1000)) == Ordering::Greater {
                    1000
                } else {
                    int.low_u128() as i64
                };
                assert_eq!((k, f), (whole, wide(frac)), "{mag} {mant:?} {shift}");
                let (k, f) = exponent(true, mag, mant, shift);
                if whole == 1000 && int.cmp(&Big::from_u64(1000)) == Ordering::Greater {
                    assert_eq!(k, -1000, "{mag} {mant:?} {shift}");
                } else {
                    assert_eq!((k, f), (-whole - 1, wide(!frac)), "{mag} {mant:?} {shift}");
                }
            }
        }
    }

    #[test]
    fn fifth_is_the_exact_division() {
        assert_eq!(fifth(0), Some(0));
        assert_eq!(fifth(5), Some(1));
        assert_eq!(fifth(4), None);
        assert_eq!(fifth(6), None);
        // The largest multiple, and the end of the range.
        assert_eq!(fifth(u64::MAX), Some(u64::MAX / 5));
        assert_eq!(fifth(u64::MAX - 1), None);
        assert_eq!(fifth(u64::MAX - 5), Some(u64::MAX / 5 - 1));
        assert_eq!(INV5.wrapping_mul(5), 1);
        let mut state = 0x9e37_79b9_7f4a_7c15u64;
        for _ in 0..2000 {
            let x = next(&mut state);
            let x = x >> (x % 64);
            assert_eq!(fifth(x), x.is_multiple_of(5).then_some(x / 5), "{x}");
            let m = (x / 5) * 5;
            assert_eq!(fifth(m), Some(x / 5), "{m}");
        }
    }

    #[test]
    fn lowest_terms_with_the_scale() {
        fn gcd(a: u64, b: u64) -> u64 {
            if b == 0 { a } else { gcd(b, a % b) }
        }
        // 250 / 1000 = 1 / 4, 48 / 16 = 3 / 1, 3 / 1000, and 5^4 / 100 = 25 / 4:
        // the scale gives two fives only.
        let (e3, e2) = (dec(3), dec(2));
        assert_eq!(lowest(250, e3), (1, 4));
        assert_eq!(lowest(48, fx_scale(4)), (3, 1));
        assert_eq!(lowest(3, e3), (3, 1000));
        assert_eq!(lowest(625, e2), (25, 4));
        assert_eq!(lowest(0, e3), (0, 1));
        assert_eq!(lowest(0, fx_scale(0)), (0, 1));
        let mut state = 0x9e37_79b9_7f4a_7c15u64;
        for (name, s) in scales() {
            let mut values = std::vec![0, 1, 2, 5, 10, s.value, s.value / 2, s.value / 5, 1 << 63];
            values.extend([
                s.value.saturating_mul(2),
                s.value.saturating_mul(5),
                u64::MAX,
            ]);
            for _ in 0..50 {
                let x = next(&mut state);
                values.push(x >> (x % 64));
                // Multiples of many twos and fives.
                values.push((x % 1000).wrapping_mul(5u64.pow((x % 27) as u32)) << (x % 13));
            }
            for v in values {
                let g = gcd(v, s.value);
                assert_eq!(lowest(v, s), (v / g, s.value / g), "{name} {v}");
            }
        }
    }

    /// The numerator and the exponents of the denominator are those of
    /// the fraction in lowest terms.
    #[test]
    fn reduced_keeps_the_exponents_of_the_denominator() {
        let (e3, e2) = (dec(3), dec(2));
        assert_eq!(reduced(250, e3), (1, 2, 0));
        assert_eq!(reduced(48, fx_scale(4)), (3, 0, 0));
        assert_eq!(reduced(3, e3), (3, 3, 3));
        assert_eq!(reduced(625, e2), (25, 2, 0));
        assert_eq!(reduced(1 << 63, fx_scale(62)), (2, 0, 0));
        assert_eq!(reduced(u64::MAX, dec(18)), (u64::MAX / 5, 18, 17));
        let mut state = 0x243f_6a88_85a3_08d3u64;
        for (name, s) in scales() {
            let mut values = std::vec![1, 2, 5, 10, s.value, 1 << 63, u64::MAX];
            values.extend([s.value / 2, s.value / 5, s.value.saturating_mul(5)]);
            for _ in 0..50 {
                let x = next(&mut state);
                values.push(x >> (x % 64));
                values.push((x % 1000).wrapping_mul(5u64.pow((x % 27) as u32)) << (x % 13));
            }
            for v in values {
                if v == 0 {
                    continue;
                }
                let (num, twos, fives) = reduced(v, s);
                let den = (1u64 << twos) * 5u64.pow(fives);
                assert_eq!((num, den), lowest(v, s), "{name} {v}");
            }
        }
    }

    #[test]
    fn exact_powers_fit_or_not() {
        assert_eq!(power(0, 5), Some(0));
        assert_eq!(power(1, u64::MAX), Some(1));
        assert_eq!(power(0, u64::MAX), Some(0));
        assert_eq!(power(2, 63), Some(1 << 63));
        assert_eq!(power(2, 64), None);
        assert_eq!(power(2, 1 << 40), None);
        assert_eq!(power(3, 40), Some(12_157_665_459_056_928_801));
        assert_eq!(power(3, 41), None);
        assert_eq!(power(u64::MAX, 1), Some(u64::MAX));
        assert_eq!(power(u64::MAX, 2), None);
        assert_eq!(power((1 << 32) - 1, 2), Some(u64::MAX - (1 << 33) + 2));
        assert_eq!(power(1 << 32, 2), None);
        assert_eq!(power(7, 1), Some(7));
    }

    #[test]
    fn exact_roots() {
        // One has every root.
        assert_eq!(root(1, 2), Some(1));
        assert_eq!(root(1, 64), Some(1));
        assert_eq!(root(1, u64::MAX), Some(1));
        // Nothing else has a root of the order 64 or more.
        assert_eq!(root(2, 64), None);
        assert_eq!(root(u64::MAX, 1 << 62), None);
        // The largest: square, cube and sixty-third roots.
        assert_eq!(root(u64::MAX - (1 << 33) + 2, 2), Some((1 << 32) - 1));
        assert_eq!(root(u64::MAX, 2), None);
        assert_eq!(root(1 << 63, 63), Some(2));
        assert_eq!(root(1 << 63, 3), Some(1 << 21));
        assert_eq!(root(1 << 63, 2), None);
        assert_eq!(root((1 << 63) - 1, 63), None);
        assert_eq!(root((1 << 63) + 1, 63), None);
        assert_eq!(root(12_157_665_459_056_928_801, 40), Some(3));
        assert_eq!(root(12_157_665_459_056_928_801, 20), Some(9));
        assert_eq!(root(12_157_665_459_056_928_800, 20), None);
        // Every base with a small power, and the values beside it.
        for b in 2..=40u64 {
            for s in 1..=40u64 {
                let Some(p) = power(s, b) else { continue };
                assert_eq!(root(p, b), Some(s), "{s}^{b}");
                if s > 1 {
                    assert_eq!(root(p - 1, b), None, "{s}^{b} - 1");
                    assert_eq!(root(p + 1, b), None, "{s}^{b} + 1");
                }
            }
        }
    }

    /// The exact path: one column per mode, both signs.
    #[test]
    fn exact_path_rounds_once() {
        let q1 = fx_scale(1);
        let d1 = dec(1);
        // (3/2)^3 = 3.375 is 6.75 steps of a half; (3/2)^2 = 2.25 is 4.5.
        // (1.5)^2 = 2.25 is 22.5 tenths; (0.3)^2 = 0.09 is 0.9 tenth;
        // (0.5)^2 = 0.25 is 2.5 tenths.
        let rows: [(i64, i32, Scale, [i64; 6]); 12] = [
            (3, 3, q1, [6, 7, 6, 7, 7, 7]),
            (-3, 3, q1, [-7, -6, -6, -7, -7, -7]),
            (3, 2, q1, [4, 5, 4, 5, 4, 5]),
            (-3, 2, q1, [4, 5, 4, 5, 4, 5]),
            (15, 2, d1, [22, 23, 22, 23, 22, 23]),
            (-15, 3, d1, [-34, -33, -33, -34, -34, -34]),
            (3, 2, d1, [0, 1, 0, 1, 1, 1]),
            (5, 2, d1, [2, 3, 2, 3, 2, 3]),
            (-5, 3, d1, [-2, -1, -1, -1, -1, -1]),
            // Negative exponents: (2/3)^2 = 0.444 is 0.89 step of a half;
            // 4^-1 = 0.25 is 2.5 tenths; (-4)^-1 is its opposite.
            (3, -2, q1, [0, 1, 0, 1, 1, 1]),
            (40, -1, d1, [2, 3, 2, 3, 2, 3]),
            (-40, -1, d1, [-3, -2, -2, -3, -2, -2]),
        ];
        for (raw, n, scale, want) in rows {
            for (mode, want) in MODES.into_iter().zip(want) {
                let got = powi(raw, n.unsigned_abs() as u64, n > 0, scale, mode);
                assert_eq!(got, Some(want), "{raw}^{n} {mode:?}");
            }
        }
    }

    #[test]
    fn exact_path_limits() {
        let one = fx_scale(0);
        for mode in MODES {
            // The denominator 2^63 is the largest taken: 2^-63 is far
            // below a step.
            let tiny = (mode == Rounding::Ceil) as i64;
            assert_eq!(exact(1, 2, 63, false, one, mode), Some(Some(tiny)));
            assert_eq!(exact(1, 2, 64, false, one, mode), None);
            assert_eq!(exact(1, 3, 40, false, one, mode), None);
            // 1.5^40 = 11057332.32...: the largest power of three.
            let want = match mode {
                Rounding::Ceil => 11_057_333,
                _ => 11_057_332,
            };
            assert_eq!(exact(3, 2, 40, false, one, mode), Some(Some(want)));
            // A numerator of 2^64 or more is taken, and found out of range.
            assert_eq!(exact(3, 1, 41, false, one, mode), Some(None));
            assert_eq!(exact(2, 1, 64, false, one, mode), Some(None));
            assert_eq!(exact(2, 1, 126, false, one, mode), Some(None));
            // From 2^127 it is not.
            assert_eq!(exact(2, 1, 127, false, one, mode), None);
            assert_eq!(exact(2, 1, 128, false, one, mode), None);
            assert_eq!(exact(3, 1, 81, false, one, mode), None);
            // The same limit with the scale.
            assert_eq!(exact(1 << 63, 1, 1, false, fx_scale(62), mode), Some(None));
            assert_eq!(exact(3, 1, 40, false, fx_scale(62), mode), Some(None));
            assert_eq!(exact(3, 1, 40, false, dec(18), mode), Some(None));
            assert_eq!(exact(2, 1, 64, false, fx_scale(62), mode), Some(None));
            assert_eq!(exact(1 << 13, 1, 5, false, fx_scale(62), mode), None);
            assert_eq!(exact(1 << 33, 1, 2, false, fx_scale(62), mode), None);
            // The scale absorbs the denominator: 2^-62 and 10^-18 are one
            // step, 2^-63 half a step, 5^-27 = 2^27 / 10^27 far less.
            assert_eq!(exact(1, 2, 62, false, fx_scale(62), mode), Some(Some(1)));
            assert_eq!(exact(1, 10, 18, false, dec(18), mode), Some(Some(1)));
            assert_eq!(exact(1, 5, 27, false, dec(18), mode), Some(Some(tiny)));
            // 5^28 is above 2^63 once the scale has taken its part.
            assert_eq!(exact(1, 5, 46, false, dec(18), mode), None);
            assert_eq!(exact(1, 25, 22, false, dec(18), mode), Some(Some(tiny)));
            assert_eq!(exact(1, 25, 23, false, dec(18), mode), None);
            assert_eq!(
                exact(1, 2, 125, false, fx_scale(62), mode),
                Some(Some(tiny))
            );
            assert_eq!(exact(1, 2, 126, false, fx_scale(62), mode), None);
            assert_eq!(exact(1, 6, 24, false, one, mode), Some(Some(tiny)));
            assert_eq!(exact(1, 6, 25, false, one, mode), None);
            // Both ends of the range, exactly.
            assert_eq!(exact(2, 1, 63, true, one, mode), Some(Some(i64::MIN)));
            assert_eq!(exact(2, 1, 63, false, one, mode), Some(None));
            assert_eq!(
                exact((1 << 63) - 1, 1, 1, false, one, mode),
                Some(Some(i64::MAX))
            );
        }
    }

    /// A square beside one is exact: the numerator has up to 127 bits.
    #[test]
    fn squares_beside_one_round_once() {
        for s in [fx_scale(62), dec(18), fx_scale(40), dec(11)] {
            let one = s.value.cast_signed();
            // (1 + k / S)^2 S = S + 2 k + k^2 / S.
            let rows: [(i64, [i64; 6]); 4] = [
                (1, [2, 3, 2, 2, 2, 2]),
                (-1, [-2, -1, -2, -2, -2, -2]),
                (3, [6, 7, 6, 6, 6, 6]),
                (-3, [-6, -5, -6, -6, -6, -6]),
            ];
            for (k, want) in rows {
                for (mode, want) in MODES.into_iter().zip(want) {
                    let got = powi(one + k, 2, true, s, mode);
                    assert_eq!(got, Some(one + want), "(1 + {k})^2 {mode:?}");
                    // The opposite base has the same square.
                    let got = powi(-one - k, 2, true, s, mode);
                    assert_eq!(got, Some(one + want), "(-1 - {k})^2 {mode:?}");
                }
            }
        }
    }

    /// Beside one, a cube and an inverse square lie just above a value of
    /// the format: within the allowance in the finest formats, where
    /// `Floor` and `Trunc` return the value below, and outside it in the
    /// others, where they are correctly rounded. `Ceil` and the nearest
    /// modes are correctly rounded in both.
    #[test]
    fn directed_modes_beside_one() {
        let fine = (54..=62).map(fx_scale).chain((17..=18).map(dec));
        let coarse = (4..=49).map(fx_scale).chain((1..=14).map(dec));
        for (outward, s) in fine.map(|s| (1, s)).chain(coarse.map(|s| (0, s))) {
            let one = s.value.cast_signed();
            // (1 + 1/S)^3 S = S + 3 + 3/S + ..., and
            // (1 + 1/S)^-2 S = S - 2 + 3/S - ...
            for (e, positive, floor) in [(3, true, one + 3), (2, false, one - 2)] {
                let want = [
                    floor - outward,
                    floor + 1,
                    floor - outward,
                    floor,
                    floor,
                    floor,
                ];
                for (mode, want) in MODES.into_iter().zip(want) {
                    let got = powi(one + 1, e, positive, s, mode);
                    assert_eq!(got, Some(want), "{} {e} {positive} {mode:?}", s.value);
                }
            }
        }
    }

    #[test]
    fn wide_powers_fit_or_not() {
        assert_eq!(power_wide(0, 5), Some(ZERO));
        assert_eq!(power_wide(1, u64::MAX), Some(w(0, 1)));
        assert_eq!(power_wide(7, 1), Some(w(0, 7)));
        assert_eq!(power_wide(7, 2), Some(w(0, 49)));
        assert_eq!(power_wide(7, 3), Some(w(0, 343)));
        assert_eq!(power_wide(u64::MAX, 1), Some(w(0, u64::MAX)));
        assert_eq!(power_wide(u64::MAX, 2), Some(w(u64::MAX - 1, 1)));
        assert_eq!(power_wide(u64::MAX, 3), None);
        assert_eq!(power_wide(2, 127), Some(w(1 << 63, 0)));
        assert_eq!(power_wide(2, 128), None);
        assert_eq!(power_wide(2, 129), None);
        assert_eq!(power_wide(2, 1 << 40), None);
        // 3^80 and 3^81 = 2^128.4.
        assert_eq!(
            power_wide(3, 80),
            Some(wide(147_808_829_414_345_923_316_083_210_206_383_297_601))
        );
        assert_eq!(power_wide(3, 81), None);
        // 2^43 cubed is 2^129: the last product overflows by one bit.
        assert_eq!(power_wide(1 << 43, 3), None);
        assert_eq!(power_wide((1 << 43) - 1, 3), None);
        assert_eq!(power_wide(1 << 42, 3), Some(w(1 << 62, 0)));
    }

    #[test]
    fn product_by_a_word() {
        let top = w(u64::MAX, u64::MAX);
        assert_eq!(times(top, 0), Some(ZERO));
        assert_eq!(times(top, 1), Some(top));
        assert_eq!(times(top, 2), None);
        assert_eq!(times(w(0, u64::MAX), u64::MAX), Some(w(u64::MAX - 1, 1)));
        // The carry of the low product overflows the high limb.
        assert_eq!(times(w(1, u64::MAX), u64::MAX), None);
        assert_eq!(times(w(1, 1), u64::MAX), Some(w(u64::MAX, u64::MAX)));
        assert_eq!(times(w(1, 2), u64::MAX), None);
        assert_eq!(times(w(3, 5), 7), Some(w(21, 35)));
    }

    #[test]
    fn trivial_cases() {
        for (name, s) in scales() {
            let one = s.value.cast_signed();
            for mode in MODES {
                for raw in [0, 1, -1, one, -one, 3, i64::MAX, i64::MIN, i64::MIN + 1] {
                    // x^0 = 1, for zero too; x^1 = x.
                    assert_eq!(powi(raw, 0, true, s, mode), Some(one), "{name} {raw}^0");
                    assert_eq!(powi(raw, 0, false, s, mode), Some(one), "{name} {raw}^-0");
                    assert_eq!(powi(raw, 1, true, s, mode), Some(raw), "{name} {raw}^1");
                    assert_eq!(pow(raw, 0, s, mode), Some(one), "{name} {raw}^0.0");
                    assert_eq!(pow(raw, one, s, mode), Some(raw), "{name} {raw}^1.0");
                }
                // Zero: to a positive power zero, to a negative one nothing.
                for e in [1, 2, 3, u64::MAX] {
                    assert_eq!(powi(0, e, true, s, mode), Some(0), "{name}");
                    assert_eq!(powi(0, e, false, s, mode), None, "{name}");
                }
                assert_eq!(pow(0, 1, s, mode), Some(0), "{name}");
                assert_eq!(pow(0, i64::MAX, s, mode), Some(0), "{name}");
                assert_eq!(pow(0, -1, s, mode), None, "{name}");
                assert_eq!(pow(0, i64::MIN, s, mode), None, "{name}");
                // One, and minus one by its parity.
                for e in [1, 2, 3, 1000, u64::MAX - 1, u64::MAX] {
                    for positive in [true, false] {
                        assert_eq!(powi(one, e, positive, s, mode), Some(one), "{name}");
                        let sign = if e & 1 == 1 { -one } else { one };
                        assert_eq!(powi(-one, e, positive, s, mode), Some(sign), "{name}");
                    }
                }
                for exp in [1, -1, 3, i64::MAX, i64::MIN, one / 2, one + 1] {
                    assert_eq!(pow(one, exp, s, mode), Some(one), "{name} 1^{exp}");
                }
                // No real power of a negative number, unless the exponent
                // is an integer.
                if s.value > 1 {
                    for raw in [-1, -one, i64::MIN] {
                        assert_eq!(pow(raw, 1, s, mode), None, "{name} {raw}");
                        assert_eq!(pow(raw, -1, s, mode), None, "{name} {raw}");
                        assert_eq!(pow(raw, one + 1, s, mode), None, "{name} {raw}");
                    }
                    if let Some(three) = one.checked_mul(3) {
                        assert_eq!(pow(-one, three, s, mode), Some(-one), "{name}");
                        assert_eq!(pow(-one, -2 * one, s, mode), Some(one), "{name}");
                    }
                }
            }
        }
    }

    /// The lowest value is a result: `(-2)^63`, and the power of the
    /// lowest value itself.
    #[test]
    fn lowest_value() {
        for mode in MODES {
            assert_eq!(powi(-2, 63, true, fx_scale(0), mode), Some(i64::MIN));
            assert_eq!(powi(2, 63, true, fx_scale(0), mode), None);
            assert_eq!(powi(i64::MIN, 1, true, fx_scale(5), mode), Some(i64::MIN));
            // (-2)^2 = 4 does not fit in Fx64<62>; (-2)^-1 = -0.5 does.
            assert_eq!(powi(i64::MIN, 2, true, fx_scale(62), mode), None);
            assert_eq!(
                powi(i64::MIN, 1, false, fx_scale(62), mode),
                Some(-(1 << 61))
            );
            assert_eq!(
                powi(i64::MIN, 3, false, fx_scale(62), mode),
                Some(-(1 << 59))
            );
        }
    }

    /// A power on the approximate path that is 0.385 of a step below the
    /// end of the range: 2689832830951352942^9 / 2^488, in `Fx64<61>`. The
    /// modes that round it up reach 2^63, which no positive value holds; the
    /// modes that round it down give the largest value. The opposite base
    /// gives the opposite, where `Ceil` and `Trunc` are the ones that fit.
    #[test]
    fn a_power_that_rounds_to_the_end_of_the_range() {
        let raw = 2_689_832_830_951_352_942;
        let want = [Some(i64::MAX), None, Some(i64::MAX), None, None, None];
        for (mode, want) in MODES.into_iter().zip(want) {
            assert_eq!(fx_powi(raw, 9, 61, mode), want, "{mode:?}");
        }
        let want = [
            Some(i64::MIN),
            Some(-i64::MAX),
            Some(-i64::MAX),
            Some(i64::MIN),
            Some(i64::MIN),
            Some(i64::MIN),
        ];
        for (mode, want) in MODES.into_iter().zip(want) {
            assert_eq!(fx_powi(-raw, 9, 61, mode), want, "{mode:?}");
        }
    }
}
