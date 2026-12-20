//! Logarithms in base 2, e and 10: the base-2 logarithm of the raw integer
//! from a table and a polynomial, the scale removed by a subtraction, and
//! one product by a constant that changes the base and applies the scale of
//! the result. See `docs/math/log.md` for the derivation of the bound.

use crate::Rounding;
use crate::convert::{at, to_i32};
use crate::trig::high3;
use crate::wide::U128;

/// `round(2^32 / (1 + (2i + 1) / 64))` for `i` in `0..32`.
pub(crate) const LOG2_INV: [u32; 32] = [
    0xfc0fc0fc, 0xf4898d60, 0xed7303b6, 0xe6c2b448, 0xe070381c, 0xda740da7, 0xd4c77b03, 0xcf6474a9,
    0xca4587e7, 0xc565c87b, 0xc0c0c0c1, 0xbc52640c, 0xb81702e0, 0xb40b40b4, 0xb02c0b03, 0xac769184,
    0xa8e83f57, 0xa57eb503, 0xa237c32b, 0x9f1165e7, 0x9c09c09c, 0x991f1a51, 0x964fda6c, 0x939a85c4,
    0x90fdbc09, 0x8e78356d, 0x8c08c08c, 0x89ae408a, 0x8767ab5f, 0x85340853, 0x83126e98, 0x81020408,
];
/// `round(-log2(LOG2_INV[i] / 2^32) * 2^62)`.
const LOG2_TABLE: [u64; 32] = [
    0x016e796861f27472,
    0x043ace27ba7d57e3,
    0x06f2109017385020,
    0x099574f147e1b0c2,
    0x0c2615e81d472b58,
    0x0ea4f7263495fcad,
    0x111307daf71cb559,
    0x137124ce6c8a0ed3,
    0x15c01a39daa7f0fe,
    0x1800a56342d58e87,
    0x1a33760a611462e9,
    0x1c592fad0c80bd40,
    0x1e726aa2157f60d7,
    0x207fb51734f85040,
    0x228193f5229bf09b,
    0x247883a85414e1e9,
    0x2664f8d5763545ba,
    0x284760fcf5aecbdb,
    0x2a20230e1e4de9e5,
    0x2bef9fe851b75060,
    0x2db632d4f1f7e58c,
    0x2f7431f29f66fd2e,
    0x3129ee9613a4685a,
    0x32d7b5a55f313db9,
    0x347dcfe726498cdd,
    0x361c824d868ccfd8,
    0x37b40e3992c22d43,
    0x3944b1b91b93a2dc,
    0x3acea7c089e55d8b,
    0x3c52285c48bbba94,
    0x3dcf68e316882719,
    0x3f469c22fb0f0a78,
];
/// `round((-1)^(n+1) / (n ln 2) * 2^62)` for `n` in `1..=10`.
const LOG2_POLY: [i64; 10] = [
    0x5c551d94ae0bf85e,
    -0x2e2a8eca5705fc2f,
    0x1ec709dc3a03fd75,
    -0x171547652b82fe17,
    0x12776c50ef9bfe79,
    -0x0f6384ee1d01feba,
    0x0d30bb153d6f6ca0,
    -0x0b8aa3b295c17f0c,
    0x0a42589ebe01547c,
    -0x093bb62877cdff3d,
];
/// `round(d * log2(10) * 2^59)` for `d` in `0..=9`.
const LOG2_POW10: [u64; 10] = [
    0x0000000000000000,
    0x1a934f0979a37160,
    0x35269e12f346e2c0,
    0x4fb9ed1c6cea541f,
    0x6a4d3c25e68dc57f,
    0x84e08b2f603136df,
    0x9f73da38d9d4a83f,
    0xba0729425378199f,
    0xd49a784bcd1b8afe,
    0xef2dc75546befc5e,
];
/// `10^d` as `(mantissa, shift)`: the value is `mantissa / 2^shift`.
const POW10_SCALE: [(u64, u32); 10] = [
    (0x8000000000000000, 63),
    (0xa000000000000000, 60),
    (0xc800000000000000, 57),
    (0xfa00000000000000, 54),
    (0x9c40000000000000, 50),
    (0xc350000000000000, 47),
    (0xf424000000000000, 44),
    (0x9896800000000000, 40),
    (0xbebc200000000000, 37),
    (0xee6b280000000000, 34),
];
/// `ln(2) * 10^d` as `(mantissa, shift)`: the value is `mantissa / 2^shift`.
const LN_2_POW10: [(u64, u32); 10] = [
    (0xb17217f7d1cf79ac, 64),
    (0xddce9df5c6435817, 61),
    (0x8aa122b99bea170e, 57),
    (0xad496b6802e49cd2, 54),
    (0xd89bc642039dc406, 51),
    (0x87615be942429a84, 47),
    (0xa939b2e392d34125, 44),
    (0xd3881f9c7788116e, 41),
    (0x843513c1cab50ae5, 37),
    (0xa54258b23d624d9e, 34),
];
/// `log10(2) * 10^d` as `(mantissa, shift)`: the value is `mantissa / 2^shift`.
const LOG10_2_POW10: [(u64, u32); 10] = [
    (0x9a209a84fbcff799, 65),
    (0xc0a8c1263ac3f57f, 62),
    (0xf0d2f16fc974f2de, 59),
    (0x9683d6e5dde917cb, 55),
    (0xbc24cc9f55635dbe, 52),
    (0xeb2dffc72abc352d, 49),
    (0x92fcbfdc7ab5a13c, 45),
    (0xb7bbefd39963098b, 42),
    (0xe5aaebc87fbbcbee, 39),
    (0x8f8ad35d4fd55f75, 35),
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

/// Bound on the error of the wide value handed to the final rounding, in
/// units of the reduction constant (that is, in units of 2^-59 of the
/// base-2 logarithm). Derived: 1.25 for the logarithm, 0.5 for the offset
/// and 1 for the rounding of the constant, 2.75 in all.
const LOG_ERR: u64 = 5;

/// `a * b / 2^62`, truncated towards zero.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "0 <= mag < 2^57 and s is 0 or -1: the result is mag or -mag"
)]
const fn mul62(a: i64, b: i64) -> i64 {
    // |a| < 2^63 and |b| <= 2^56 at every call: the quotient fits.
    let mag = U128::mul(a.unsigned_abs(), b.unsigned_abs())
        .shr(62)
        .lo
        .cast_signed();
    // The sign of the product, as 0 or -1: negate by (mag ^ s) - s.
    let s = (a ^ b) >> 63;
    (mag ^ s) - s
}

/// `log2(a) * 2^59` for `a` in `1..2^31`: within 1.25 of the true value,
/// and exact when `a` is a power of two.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "a is below 2^31 and not a power of two here: e <= 30; m < 2^31 and inv < 2^32, so the product is below 2^63; |r| < 2^56 keeps |h| below 1.02 * |q1| < 2^63; the table entry is below 2^62; e * 2^59 + 2^61 < 2^64"
)]
pub(crate) const fn log2_int(a: u32) -> u64 {
    // a = 2^e * m with m in [1, 2).
    // `a | 1` has the leading bit of `a` and is visibly not zero.
    let e = (a | 1).ilog2();
    if a.is_power_of_two() {
        return (e as u64) << 59;
    }
    // m * 2^30, and the five bits after its leading one.
    let m = a << (30 - e);
    let i = ((m >> 25) & 31) as usize;
    let (Some(inv), Some(table)) = (at(&LOG2_INV, i), at(&LOG2_TABLE, i)) else {
        return 0;
    };
    // m * inv = 1 + r exactly, with |r| < 1/64: r * 2^62.
    // The product is (1 + r) * 2^62, below 2^63.
    let r = (m as u64 * inv as u64).cast_signed() - (1 << 62);
    // log2(1 + r) = r * (q1 + r * (q2 + ...)), by Horner's rule.
    let mut h = 0i64;
    let mut n = LOG2_POLY.len();
    while n > 0 {
        n -= 1;
        let Some(q) = at(&LOG2_POLY, n) else {
            return 0;
        };
        h = q + mul62(h, r);
    }
    // log2(m) = -log2(inv) + log2(1 + r), in (0, 1): never negative, since
    // m >= 1 + 2^-30 here.
    // The table entry is below 2^62 and the sum is positive.
    let frac = (table.cast_signed() + mul62(h, r)).cast_unsigned();
    ((e as u64) << 59) + (frac >> 3)
}

/// The largest scale served by [`log2_short`]: 2^16, so `Fx32<F>` up to
/// `F = 16` and `Dec32<D>` up to `D = 4`.
pub(crate) const SHORT_SCALE: u32 = 1 << 16;
/// The largest `F` of that scale.
const SHORT_F: u32 = 16;
/// The terms of the polynomial that the short kernel keeps.
const SHORT_TERMS: usize = 5;
/// The short kernel works in units of 2^-38 of the base-2 logarithm, not
/// 2^-59: 21 bits less.
pub(crate) const SHORT_SHIFT: u32 = 21;

/// `h * z / 2^32` rounded down, for `z` below 2^32: two products of 32
/// bits. The product of the high half is whole, so only the low one is cut.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "z and the halves of h are below 2^32, so the two products fit and their sum is below h"
)]
const fn times32(h: u64, z: u64) -> u64 {
    (h >> 32) * z + (((h & 0xffff_ffff) * z) >> 32)
}

/// [`log2_int`] to 2^-37, for the formats of a scale up to
/// [`SHORT_SCALE`], with products of 32 bits: within 2^21.8 units of the
/// true value, and exact when `a` is a power of two.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "a is below 2^31 and not a power of two here: e <= 30; m < 2^31 and inv < 2^32, so p < 2^63; each difference is taken in the branch where it is not negative; z < 2^26 and the halves of h are below 2^32; h stays below 1.02 * 1.45 * 2^62; rho < 2^56; the table entry is below 2^62 and w below 2^57; e * 2^59 + 2^61 < 2^64"
)]
pub(crate) const fn log2_short(a: u32) -> u64 {
    let e = (a | 1).ilog2();
    if a.is_power_of_two() {
        return (e as u64) << 38;
    }
    let m = a << (30 - e);
    let i = ((m >> 25) & 31) as usize;
    let (Some(inv), Some(table)) = (at(&LOG2_INV, i), at(&LOG2_TABLE, i)) else {
        return 0;
    };
    // m * inv = 1 + r exactly, with |r| < 1/64: its sign, and |r| * 2^62.
    let p = m as u64 * inv as u64;
    let negative = p < 1 << 62;
    let rho = if negative {
        (1 << 62) - p
    } else {
        p - (1 << 62)
    };
    // |r| in units of 2^-32 for the polynomial.
    let z = rho >> 30;
    // log2(1 + r) = r (q1 - r (q2 - ...)): the coefficients alternate, so
    // for a negative r every term has the sign of the first.
    let Some((c, _)) = LOG2_POLY.split_at_checked(SHORT_TERMS) else {
        return 0;
    };
    let mut h = 0u64;
    let mut n = c.len();
    while n > 0 {
        n -= 1;
        let Some(q) = at(c, n) else {
            return 0;
        };
        let t = times32(h, z);
        h = if negative {
            q.unsigned_abs() + t
        } else {
            q.unsigned_abs() - t
        };
    }
    // |log2(1 + r)| in units of 2^-62, less at most two.
    let w = high3(rho << 2, h);
    let frac = if negative { table - w } else { table + w };
    ((e as u64) << 38) + (frac >> 24)
}

/// `(log - off) * mant` as a sign (`true` for negative) and a
/// magnitude, where `log` is `log2_int(a)`, `off` is a multiple of 2^-59 and the product is in
/// units of 2^-59 of the constant: within `LOG_ERR * mant` of the true
/// value.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "each difference is taken in the branch where it is not negative"
)]
const fn log_wide(log: u64, off: u64, mant: u64) -> (bool, U128) {
    let neg = log < off;
    let mag = if neg { off - log } else { log - off };
    (neg, U128::mul(mag, mant))
}

/// `(log2(a) - off) * mant / 2^shift` rounded per `mode`: the result of a
/// logarithm in steps of its format. Faithful: the directed modes round
/// the lower or the upper end of the error interval. `None` if the result
/// does not fit.
const fn log_scaled(a: u32, off: u64, mant: u64, shift: u32, mode: Rounding) -> Option<i32> {
    log_round(log2_int(a), off, mant, shift, mode)
}

/// [`log_scaled`] with the short kernel, for a scale of at most
/// [`SHORT_SCALE`]: the same value in units of 2^-38, so that the allowance
/// of `log_round`, `LOG_ERR` units, is 2^21 times wider.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "the shift is a constant of the tables less at most 16, 33 at least"
)]
const fn log_scaled_short(a: u32, off: u64, mant: u64, shift: u32, mode: Rounding) -> Option<i32> {
    log_round(
        log2_short(a),
        off >> SHORT_SHIFT,
        mant,
        shift - SHORT_SHIFT,
        mode,
    )
}

/// The scaling and the rounding of `log_scaled`, for a logarithm `log` in
/// units of 2^-59.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "the shift is at most 65, a constant of the tables; mag < 2^57"
)]
pub(crate) const fn log_round(
    log: u64,
    off: u64,
    mant: u64,
    shift: u32,
    mode: Rounding,
) -> Option<i32> {
    let (neg, wide) = log_wide(log, off, mant);
    let err = U128::mul(LOG_ERR, mant);
    let n = 59 + shift;
    // The lower end of the interval, as a sign and a magnitude. (An
    // interval that contains zero cannot arise from the six entry points:
    // away from the exact points the magnitude is far above the allowance.
    // The cases are kept so that this function is right on its own.)
    let low = if neg {
        (true, wide.add(err))
    } else if wide.lt(err) {
        (true, err.sub(wide))
    } else {
        (false, wide.sub(err))
    };
    let high = if !neg {
        (false, wide.add(err))
    } else if wide.lt(err) {
        (false, err.sub(wide))
    } else {
        (true, wide.sub(err))
    };
    let (neg, mag) = match mode {
        // Down: a negative value by raising its magnitude.
        Rounding::Floor => (
            low.0,
            low.1.shr_round(
                n,
                if low.0 {
                    Rounding::Ceil
                } else {
                    Rounding::Floor
                },
            ),
        ),
        Rounding::Ceil => (
            high.0,
            high.1.shr_round(
                n,
                if high.0 {
                    Rounding::Floor
                } else {
                    Rounding::Ceil
                },
            ),
        ),
        // Towards zero: the end of the interval nearer to zero, or zero
        // when the interval contains it.
        Rounding::Trunc => {
            if wide.lt(err) {
                (false, U128 { hi: 0, lo: 0 })
            } else {
                (neg, wide.sub(err).shr_round(n, Rounding::Floor))
            }
        }
        // A tie of a negative value towards +infinity lowers the magnitude:
        // half-down of w is half-up of w - 1 (w is not zero here).
        Rounding::NearestTiesUp if neg => (
            neg,
            wide.sub(U128::ONE).shr_round(n, Rounding::NearestTiesAway),
        ),
        _ => (neg, wide.shr_round(n, mode)),
    };
    // The shift is at least 71 bits: the magnitude is below 2^57.
    let mag = mag.lo.cast_signed();
    exact(if neg { -mag } else { mag })
}

/// `k` when `v = 10^k`, for `v` positive.
const fn power_of_ten(v: u32) -> Option<u32> {
    match v.checked_ilog10() {
        Some(k) if 10u32.pow(k) == v => Some(k),
        _ => None,
    }
}

/// An exact result, when it fits.
const fn exact(v: i64) -> Option<i32> {
    to_i32(v)
}

/// `log2(x)` for `x = raw / 2^f`, as a raw value of the same format.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "the count of zeros and f are at most 31: the product is below 2^35; the constant shift is 63 and f <= 30"
)]
pub(crate) const fn fx_log2(raw: i32, f: u32, mode: Rounding) -> Option<i32> {
    if raw <= 0 {
        return None;
    }
    let a = raw.unsigned_abs();
    if a.is_power_of_two() {
        // 2^(e - f): the integer e - f.
        // The exponent of a power of two is its count of trailing zeros.
        return exact((a.trailing_zeros() as i64 - f as i64) * (1 << f));
    }
    let (mant, shift) = POW10_SCALE[0];
    if f <= SHORT_F {
        return log_scaled_short(a, (f as u64) << 59, mant, shift - f, mode);
    }
    log_scaled(a, (f as u64) << 59, mant, shift - f, mode)
}

/// `ln(x)` for `x = raw / 2^f`.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "the constant shift is 64 and f, the F of an Fx32, is at most 30"
)]
pub(crate) const fn fx_ln(raw: i32, f: u32, mode: Rounding) -> Option<i32> {
    if raw <= 0 {
        return None;
    }
    if raw == 1 << f {
        return Some(0);
    }
    let (mant, shift) = LN_2_POW10[0];
    if f <= SHORT_F {
        return log_scaled_short(raw.unsigned_abs(), (f as u64) << 59, mant, shift - f, mode);
    }
    log_scaled(raw.unsigned_abs(), (f as u64) << 59, mant, shift - f, mode)
}

/// `log10(x)` for `x = raw / 2^f`.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "f is the F of an Fx32, at most 30: 2^f - 1 fits an i32; the constant shift is 65"
)]
pub(crate) const fn fx_log10(raw: i32, f: u32, mode: Rounding) -> Option<i32> {
    if raw <= 0 {
        return None;
    }
    if raw & ((1 << f) - 1) == 0 {
        // An integer: exact when it is a power of ten.
        if let Some(k) = power_of_ten((raw >> f).unsigned_abs()) {
            return exact((k as i64) << f);
        }
    }
    let (mant, shift) = LOG10_2_POW10[0];
    if f <= SHORT_F {
        return log_scaled_short(raw.unsigned_abs(), (f as u64) << 59, mant, shift - f, mode);
    }
    log_scaled(raw.unsigned_abs(), (f as u64) << 59, mant, shift - f, mode)
}

/// `log2(x)` for `x = raw / 10^d`.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "q * scale <= a and q * a <= scale, q being the quotient; a > 0; the count of zeros is at most 31 and the scale at most 10^9"
)]
pub(crate) const fn dec_log2(raw: i32, d: usize, mode: Rounding) -> Option<i32> {
    let (Some(scale), Some(off), Some((mant, shift))) =
        (at(&POW10, d), at(&LOG2_POW10, d), at(&POW10_SCALE, d))
    else {
        return None;
    };
    if raw <= 0 {
        return None;
    }
    let a = raw.unsigned_abs();
    // x = 2^k: exact. Upward, raw = 2^k * 10^d; downward, raw * 2^k =
    // 10^d (then k <= d, since 2^k divides 10^d).
    if a >= scale {
        // The scale is a power of ten: the early return is unreachable.
        let Some(q) = a.checked_div(scale) else {
            return None;
        };
        if q * scale == a && q.is_power_of_two() {
            return exact(q.trailing_zeros() as i64 * scale as i64);
        }
    } else {
        let q = scale / a;
        if q * a == scale && q.is_power_of_two() {
            return exact(-(q.trailing_zeros() as i64) * scale as i64);
        }
    }
    if scale <= SHORT_SCALE {
        return log_scaled_short(a, off, mant, shift, mode);
    }
    log_scaled(a, off, mant, shift, mode)
}

/// `ln(x)` for `x = raw / 10^d`.
pub(crate) const fn dec_ln(raw: i32, d: usize, mode: Rounding) -> Option<i32> {
    let (Some(scale), Some(off), Some((mant, shift))) =
        (at(&POW10, d), at(&LOG2_POW10, d), at(&LN_2_POW10, d))
    else {
        return None;
    };
    if raw <= 0 {
        return None;
    }
    if raw.unsigned_abs() == scale {
        return Some(0);
    }
    if scale <= SHORT_SCALE {
        return log_scaled_short(raw.unsigned_abs(), off, mant, shift, mode);
    }
    log_scaled(raw.unsigned_abs(), off, mant, shift, mode)
}

/// `log10(x)` for `x = raw / 10^d`.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "k and d are at most 9 and the scale at most 10^9: the product is within 2^34"
)]
pub(crate) const fn dec_log10(raw: i32, d: usize, mode: Rounding) -> Option<i32> {
    let (Some(scale), Some(off), Some((mant, shift))) =
        (at(&POW10, d), at(&LOG2_POW10, d), at(&LOG10_2_POW10, d))
    else {
        return None;
    };
    if raw <= 0 {
        return None;
    }
    // raw = 10^k: the integer k - d.
    if let Some(k) = power_of_ten(raw.unsigned_abs()) {
        // k and d are at most 9.
        return exact((k.cast_signed() as i64 - d.cast_signed() as i64) * scale as i64);
    }
    if scale <= SHORT_SCALE {
        return log_scaled_short(raw.unsigned_abs(), off, mant, shift, mode);
    }
    log_scaled(raw.unsigned_abs(), off, mant, shift, mode)
}

#[cfg(test)]
#[allow(
    clippy::indexing_slicing,
    reason = "test code: an index out of range fails the test"
)]
mod tests {
    use super::*;
    use crate::big::{Base, Big, FRAC, inv_ln, ln_int, ln2, ln10, round_at};
    use std::cmp::Ordering;

    const MODES: [Rounding; 6] = [
        Rounding::Floor,
        Rounding::Ceil,
        Rounding::Trunc,
        Rounding::NearestTiesAway,
        Rounding::NearestTiesEven,
        Rounding::NearestTiesUp,
    ];

    /// `log2(a)` as a fixed-point real.
    fn log2_real(a: u64) -> Big {
        ln_int(a).mul_real(&inv_ln(Base::Two))
    }

    #[test]
    fn tables_are_the_documented_values() {
        for i in 0..32u64 {
            // round(2^38 / (65 + 2i)), from the integer quotient.
            let den = 65 + 2 * i;
            let inv = ((1u64 << 39) / den).div_ceil(2);
            assert_eq!(LOG2_INV[i as usize] as u64, inv, "INV {i}");
            // 32 - log2(inv), at 2^62.
            let table = Big::real(32).sub(&log2_real(inv));
            assert_eq!(
                LOG2_TABLE[i as usize] as u128,
                round_at(&table, 62),
                "TABLE {i}"
            );
        }
        for n in 1..=10u64 {
            let q = round_at(&inv_ln(Base::Two).div_u64(n), 62) as i64;
            let q = if n % 2 == 0 { -q } else { q };
            assert_eq!(LOG2_POLY[n as usize - 1], q, "POLY {n}");
        }
        let log2_10 = ln10().mul_real(&inv_ln(Base::Two));
        for d in 0..10u64 {
            assert_eq!(
                LOG2_POW10[d as usize] as u128,
                round_at(&log2_10.mul_u64(d), 59),
                "LOG2_POW10 {d}"
            );
            assert_eq!(POW10[d as usize] as u64, 10u64.pow(d as u32));
        }
    }

    /// Each reduction constant is a normalised mantissa (top bit set) within
    /// half a unit of its value.
    #[test]
    fn reduction_constants_are_the_documented_values() {
        let log10_2 = ln2().mul_real(&inv_ln(Base::Ten));
        for d in 0..10usize {
            let scale = 10u64.pow(d as u32);
            for (name, table, value) in [
                ("POW10_SCALE", &POW10_SCALE, Big::real(scale)),
                ("LN_2_POW10", &LN_2_POW10, ln2().mul_u64(scale)),
                ("LOG10_2_POW10", &LOG10_2_POW10, log10_2.mul_u64(scale)),
            ] {
                let (mant, shift) = table[d];
                assert!(mant >= 1 << 63, "{name}[{d}] is not normalised");
                // The entry for d = 0 serves Fx32<F> with a shift of
                // shift - F: it must not go below zero.
                assert!(shift >= 30 && 59 + shift < 128, "{name}[{d}] shift");
                assert_eq!(mant as u128, round_at(&value, shift), "{name}[{d}]");
            }
        }
    }

    /// The error of `log2_int`, in units of 2^-59, as a fixed-point real.
    fn kernel_error(a: u32) -> Big {
        let got = Big::from_u64(log2_int(a)).shl(FRAC - 59);
        got.abs_diff(&log2_real(a as u64)).shl(59)
    }

    #[test]
    fn kernel_is_within_its_derived_bound() {
        // Derived in docs/math/log.md: below 1.25 units of 2^-59.
        let bound = Big::real(5).shr(2);
        let mut worst = Big::zero();
        let mut check = |a: u32| {
            let err = kernel_error(a);
            assert!(err.cmp(&bound) == Ordering::Less, "log2_int({a})");
            if err.cmp(&worst) == Ordering::Greater {
                worst = err;
            }
        };
        for a in 1..=4096 {
            check(a);
        }
        // Both ends of each table interval, at several exponents.
        for e in [6, 7, 12, 20, 29, 30] {
            for i in 0..32u32 {
                let lo = (32 + i) << (e - 5);
                check(lo);
                check(lo + 1);
                check(lo + (1 << (e - 5)) - 1);
            }
        }
        let mut x = 0x9e37_79b9_7f4a_7c15u64;
        for _ in 0..20_000 {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            let a = (x >> 33) as u32;
            check(a.max(1) >> (x % 31) as u32 | 1);
        }
        check(i32::MAX as u32);
        // The worst argument of an exhaustive scan.
        check(1_963_066_029);
        // The measured worst case recorded in the book is 1.06: the
        // truncation to 2^-59 alone comes close to 1.
        assert!(worst.cmp(&Big::real(105).div_u64(100)) == Ordering::Greater);
        assert!(worst.cmp(&Big::real(107).div_u64(100)) == Ordering::Less);
    }

    /// The whole error before the final rounding, in units of the
    /// constant: logarithm, offset and constant together.
    #[test]
    fn wide_value_is_within_its_derived_bound() {
        // Derived in docs/math/log.md: below 2.75 units; the code allows 5.
        let bound = Big::real(11).shr(2);
        let mut worst = Big::zero();
        let log10_2 = ln2().mul_real(&inv_ln(Base::Ten));
        let mut x = 0x2545_f491_4f6c_dd1du64;
        for d in 0..10usize {
            let scale = 10u64.pow(d as u32);
            let off_true = ln10().mul_real(&inv_ln(Base::Two)).mul_u64(d as u64);
            for (table, c) in [
                (&POW10_SCALE, Big::real(scale)),
                (&LN_2_POW10, ln2().mul_u64(scale)),
                (&LOG10_2_POW10, log10_2.mul_u64(scale)),
            ] {
                let (mant, shift) = table[d];
                for i in 0..400 {
                    x ^= x << 13;
                    x ^= x >> 7;
                    x ^= x << 17;
                    let a = match i {
                        0 => 1,
                        1 => i32::MAX as u32,
                        2 => 3,
                        // The worst argument of an exhaustive scan.
                        3 => 1_977_465_101,
                        _ => ((x >> 33) as u32 >> (x % 31) as u32) | 1,
                    };
                    let (neg, wide) = log_wide(log2_int(a), LOG2_POW10[d], mant);
                    // The true value of (log2(a) - d log2(10)) * c, and the
                    // computed one, both in steps; then in units of the
                    // constant, 2^-59 * c of a step.
                    let log = log2_real(a as u64);
                    assert_eq!(neg, log.cmp(&off_true) == Ordering::Less, "sign {a} {d}");
                    let want = log.abs_diff(&off_true).mul_real(&c);
                    let got = Big(std::vec![wide.lo, wide.hi]).shl(FRAC - 59 - shift);
                    // err / (c * 2^-59) = err * 2^59 / c, with 1/c from the
                    // mantissa (accurate enough for a measurement).
                    let units = got.abs_diff(&want).shl(59 + shift).div_u64(mant);
                    assert!(units.cmp(&bound) == Ordering::Less, "{a} D={d}");
                    if units.cmp(&worst) == Ordering::Greater {
                        worst = units;
                    }
                }
            }
        }
        // The measured worst case recorded in the book: 1.79.
        assert!(worst.cmp(&Big::real(178).div_u64(100)) == Ordering::Greater);
        assert!(worst.cmp(&Big::real(180).div_u64(100)) == Ordering::Less);
    }

    /// The product of the short polynomial, against the one on 128 bits:
    /// the quotient by 2^32, rounded down. Both halves of `h` count.
    #[test]
    fn times32_is_the_product() {
        // By hand: the high half alone, the low half alone, and both.
        assert_eq!(times32(5 << 32, 7), 35);
        assert_eq!(times32(0xffff_ffff, 1 << 26), (1 << 26) - 1);
        assert_eq!(times32((3 << 32) | (1 << 31), 10), 35);
        // (2^32 - 1)^2 + (2^32 - 2) = 2^64 - 2^32 - 1.
        assert_eq!(times32(u64::MAX, u32::MAX as u64), u64::MAX - (1 << 32));
        let mut x = 0x9e37_79b9_7f4a_7c15u64;
        for _ in 0..2_000 {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            let (h, z) = (x, x.rotate_left(21) >> 38);
            let want = ((h as u128 * z as u128) >> 32) as u64;
            assert_eq!(times32(h, z), want, "{h:#x} {z:#x}");
        }
    }

    /// The error of `log2_short`, in units of 2^-38, as a fixed-point real.
    fn short_error(a: u32) -> Big {
        let got = Big::from_u64(log2_short(a)).shl(FRAC - 38);
        got.abs_diff(&log2_real(a as u64)).shl(38)
    }

    #[test]
    fn short_kernel_is_within_its_derived_bound() {
        // Derived in docs/math/log.md: below 2.74 units of 2^-38.
        let bound = Big::real(274).div_u64(100);
        let mut worst = Big::zero();
        let mut check = |a: u32| {
            let err = short_error(a);
            assert!(err.cmp(&bound) == Ordering::Less, "log2_short({a})");
            if err.cmp(&worst) == Ordering::Greater {
                worst = err;
            }
        };
        for a in 1..=4096 {
            check(a);
        }
        // Both ends of each table interval, where |r| is largest, at
        // several exponents.
        for e in [6, 7, 12, 20, 29, 30] {
            for i in 0..32u32 {
                let lo = (32 + i) << (e - 5);
                check(lo);
                check(lo + 1);
                check(lo + (1 << (e - 5)) - 1);
            }
        }
        let mut x = 0x9e37_79b9_7f4a_7c15u64;
        for _ in 0..20_000 {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            let a = (x >> 33) as u32;
            check(a.max(1) >> (x % 31) as u32 | 1);
        }
        check(i32::MAX as u32);
        // The measured worst case recorded in the book: 1.40.
        assert!(
            worst.cmp(&Big::real(SHORT_WORST.0).div_u64(100)) == Ordering::Greater
                && worst.cmp(&Big::real(SHORT_WORST.1).div_u64(100)) == Ordering::Less,
            "{:?}",
            worst.shl(7).shr(FRAC).low_u128()
        );
    }

    /// The band of the measured worst error of `log2_short`, in hundredths
    /// of a unit of 2^-38.
    const SHORT_WORST: (u64, u64) = (135, 145);

    #[test]
    fn short_kernel_is_exact_on_powers_of_two() {
        for e in 0..31 {
            assert_eq!(log2_short(1 << e), (e as u64) << 38);
        }
    }

    /// The short kernel is the full one, to its precision: by hand at a few
    /// arguments, and the two signs of the reduced argument.
    #[test]
    fn short_kernel_is_the_full_one_cut() {
        // log2(3) = 1.584962500721156...: in units of 2^-38,
        // 435 671 174 782.96.
        assert!(log2_short(3).abs_diff(435_671_174_782) <= 2);
        // log2(10) = 3.321928094887362...: 913 124 641 741.11.
        assert!(log2_short(10).abs_diff(913_124_641_741) <= 2);
        for a in [3u32, 5, 7, 10, 1000, 65_537, 123_456_789, i32::MAX as u32] {
            let (short, full) = (log2_short(a), log2_int(a) >> SHORT_SHIFT);
            assert!(short.abs_diff(full) <= 3, "{a}: {short} {full}");
        }
        // 65/64 and 67/64 are the two ends of the first table interval:
        // the product by its inverse is above one for the second and
        // below it for the first.
        let inv = LOG2_INV[0] as u64;
        assert!((65u64 << 24) * inv < 1 << 62 && (67u64 << 24) * inv > 1 << 62);
        for a in [65u32, 67] {
            let (short, full) = (log2_short(a), log2_int(a) >> SHORT_SHIFT);
            assert!(short.abs_diff(full) <= 3, "{a}: {short} {full}");
        }
    }

    /// The whole error of the short path before the final rounding, in
    /// units of 2^-38 of the constant: logarithm, offset and constant.
    #[test]
    fn short_wide_value_is_within_its_derived_bound() {
        // Derived in docs/math/log.md: below 3.75 units; the allowance of
        // the rounding is LOG_ERR = 5.
        let bound = Big::real(15).shr(2);
        let mut worst = Big::zero();
        let log10_2 = ln2().mul_real(&inv_ln(Base::Ten));
        let mut x = 0x2545_f491_4f6c_dd1du64;
        for d in 0..=4usize {
            let scale = 10u64.pow(d as u32);
            assert!(scale <= SHORT_SCALE as u64);
            let off_true = ln10().mul_real(&inv_ln(Base::Two)).mul_u64(d as u64);
            for (table, c) in [
                (&POW10_SCALE, Big::real(scale)),
                (&LN_2_POW10, ln2().mul_u64(scale)),
                (&LOG10_2_POW10, log10_2.mul_u64(scale)),
            ] {
                let (mant, shift) = table[d];
                for i in 0..400 {
                    x ^= x << 13;
                    x ^= x >> 7;
                    x ^= x << 17;
                    let a = match i {
                        0 => 1,
                        1 => i32::MAX as u32,
                        2 => 3,
                        _ => ((x >> 33) as u32 >> (x % 31) as u32) | 1,
                    };
                    let (neg, wide) = log_wide(log2_short(a), LOG2_POW10[d] >> SHORT_SHIFT, mant);
                    let log = log2_real(a as u64);
                    assert_eq!(neg, log.cmp(&off_true) == Ordering::Less, "sign {a} {d}");
                    let want = log.abs_diff(&off_true).mul_real(&c);
                    let got = Big(std::vec![wide.lo, wide.hi]).shl(FRAC - 38 - shift);
                    let units = got.abs_diff(&want).shl(38 + shift).div_u64(mant);
                    assert!(units.cmp(&bound) == Ordering::Less, "{a} D={d}");
                    if units.cmp(&worst) == Ordering::Greater {
                        worst = units;
                    }
                }
            }
        }
        // The measured worst case recorded in the book: 1.69.
        assert!(
            worst.cmp(&Big::real(SHORT_WIDE_WORST.0).div_u64(100)) == Ordering::Greater
                && worst.cmp(&Big::real(SHORT_WIDE_WORST.1).div_u64(100)) == Ordering::Less,
            "{:?}",
            worst.shl(7).shr(FRAC).low_u128()
        );
    }

    /// The band of the measured worst error of the short path, in
    /// hundredths of a unit.
    const SHORT_WIDE_WORST: (u64, u64) = (164, 174);

    /// The short kernel serves the scales up to 2^16 and no other: at an
    /// argument where the two kernels differ, each entry point returns the
    /// value of its own.
    #[test]
    fn short_kernel_is_for_the_small_scales() {
        use Rounding::Floor;
        // Found by comparing the two kernels on every argument: in
        // `Fx32<16>`, ln(764941 / 2^16) is 161 035.000 000 83 steps.
        let a = 764_941;
        let (mant, shift) = LN_2_POW10[0];
        let at = |f: u32| {
            let off = (f as u64) << 59;
            (
                fx_ln(a, f, Floor),
                log_scaled_short(a as u32, off, mant, shift - f, Floor),
                log_scaled(a as u32, off, mant, shift - f, Floor),
            )
        };
        assert_eq!(at(16), (Some(161_034), Some(161_034), Some(161_035)));
        // One more bit of scale: the full kernel.
        let (got, _, full) = at(17);
        assert_eq!(got, full);
        // The same value, one bit finer: 2 * (161 035.000 000 83 - ln 2 *
        // 2^16) = 231 217.12.
        assert_eq!(got, Some(231_217));
        // The six functions at an argument where the two kernels differ
        // under Floor (found in the same way): each takes the short one at
        // the threshold.
        type FxLog = fn(i32, u32, Rounding) -> Option<i32>;
        type DecLog = fn(i32, usize, Rounding) -> Option<i32>;
        let fx: [(i32, (u64, u32), FxLog); 3] = [
            (764_941, LN_2_POW10[0], fx_ln),
            (2_166_731, POW10_SCALE[0], fx_log2),
            (865_807, LOG10_2_POW10[0], fx_log10),
        ];
        for (raw, (m, s), call) in fx {
            let (a, off) = (raw as u32, 16 << 59);
            let short = log_scaled_short(a, off, m, s - 16, Floor);
            assert_ne!(short, log_scaled(a, off, m, s - 16, Floor), "{raw}");
            assert_eq!(call(raw, 16, Floor), short, "{raw}");
        }
        type Tables = [(u64, u32); 10];
        let dec: [(i32, &Tables, DecLog); 3] = [
            (15_127_735, &LN_2_POW10, dec_ln),
            (33_757_679, &POW10_SCALE, dec_log2),
            (7_120_328, &LOG10_2_POW10, dec_log10),
        ];
        for (raw, table, call) in dec {
            let (a, off, (m, s)) = (raw as u32, LOG2_POW10[4], table[4]);
            let short = log_scaled_short(a, off, m, s, Floor);
            assert_ne!(short, log_scaled(a, off, m, s, Floor), "{raw}");
            assert_eq!(call(raw, 4, Floor), short, "{raw}");
        }
        // The three functions of each type, on each side of the threshold,
        // on other arguments.
        for raw in [3, 12_345, 764_941, 7_017_810, i32::MAX] {
            let a = raw as u32;
            for mode in MODES {
                for f in [0, 9, 16] {
                    let off = (f as u64) << 59;
                    let short = |(m, s): (u64, u32)| log_scaled_short(a, off, m, s - f, mode);
                    assert_eq!(fx_log2(raw, f, mode), short(POW10_SCALE[0]));
                    assert_eq!(fx_ln(raw, f, mode), short(LN_2_POW10[0]));
                    assert_eq!(fx_log10(raw, f, mode), short(LOG10_2_POW10[0]));
                }
                for f in [17, 24, 30] {
                    let off = (f as u64) << 59;
                    let full = |(m, s): (u64, u32)| log_scaled(a, off, m, s - f, mode);
                    assert_eq!(fx_log2(raw, f, mode), full(POW10_SCALE[0]));
                    assert_eq!(fx_ln(raw, f, mode), full(LN_2_POW10[0]));
                    assert_eq!(fx_log10(raw, f, mode), full(LOG10_2_POW10[0]));
                }
                for d in 0..=9usize {
                    let off = LOG2_POW10[d];
                    let run = |(m, s): (u64, u32)| {
                        if d <= 4 {
                            log_scaled_short(a, off, m, s, mode)
                        } else {
                            log_scaled(a, off, m, s, mode)
                        }
                    };
                    assert_eq!(dec_log2(raw, d, mode), run(POW10_SCALE[d]), "{raw} {d}");
                    assert_eq!(dec_ln(raw, d, mode), run(LN_2_POW10[d]), "{raw} {d}");
                    assert_eq!(dec_log10(raw, d, mode), run(LOG10_2_POW10[d]), "{raw} {d}");
                }
            }
        }
    }

    /// The short kernel, one column per mode: Floor, Ceil, Trunc, Away,
    /// Even, Up.
    #[test]
    fn short_kernel_rounds_once_in_every_mode() {
        type Call = fn(i32, Rounding) -> Option<i32>;
        // Fx32<16>. ln(3) = 71 998.65 steps, log2(3) = 103 872.10,
        // log10(3) = 31 268.62; of 21845 / 2^16 (one third, rounded down):
        // -71 999.65, -103 873.55, -31 269.05; ln(10) = 150 902.22;
        // ln(100 / 2^16) = -425 013.06.
        let fx: [(Call, i32, i32, bool); 8] = [
            (|r, m| fx_ln(r, 16, m), 196_608, 71_998, true),
            (|r, m| fx_log2(r, 16, m), 196_608, 103_872, false),
            (|r, m| fx_log10(r, 16, m), 196_608, 31_268, true),
            (|r, m| fx_ln(r, 16, m), 21_845, -72_000, false),
            (|r, m| fx_log2(r, 16, m), 21_845, -103_874, false),
            (|r, m| fx_log10(r, 16, m), 21_845, -31_270, true),
            (|r, m| fx_ln(r, 16, m), 655_360, 150_902, false),
            (|r, m| fx_ln(r, 16, m), 100, -425_014, true),
        ];
        // Dec32<4>. ln(3) = 10 986.12, log2(3) = 15 849.63, log10(3) =
        // 4 771.21; of 0.3333: -10 987.12, -15 851.07, -4 771.65;
        // ln(123.4567) = 48 158.90; log10(0.0007) = -31 549.02.
        let dec: [(Call, i32, i32, bool); 8] = [
            (|r, m| dec_ln(r, 4, m), 30_000, 10_986, false),
            (|r, m| dec_log2(r, 4, m), 30_000, 15_849, true),
            (|r, m| dec_log10(r, 4, m), 30_000, 4_771, false),
            (|r, m| dec_ln(r, 4, m), 3_333, -10_988, true),
            (|r, m| dec_log2(r, 4, m), 3_333, -15_852, true),
            (|r, m| dec_log10(r, 4, m), 3_333, -4_772, false),
            (|r, m| dec_ln(r, 4, m), 1_234_567, 48_158, true),
            (|r, m| dec_log10(r, 4, m), 7, -31_550, true),
        ];
        // `floor` is the result of Floor, and `up` whether the nearest
        // value is the one above it.
        for (call, raw, floor, up) in fx.into_iter().chain(dec) {
            let near = floor + up as i32;
            let trunc = if floor < 0 { floor + 1 } else { floor };
            let want = [floor, floor + 1, trunc, near, near, near];
            for (mode, w) in MODES.into_iter().zip(want) {
                assert_eq!(call(raw, mode), Some(w), "{raw} {mode:?}");
            }
        }
    }

    /// Documented behaviour of the short kernel: a true result within its
    /// allowance of a representable value makes a directed mode step
    /// outward, and one beside the middle of two values lets a nearest
    /// mode take either. Arguments found by comparing the two kernels on
    /// every positive argument of `Fx32<16>` and of `Dec32<4>`.
    #[test]
    fn short_kernel_steps_outward_beside_a_boundary() {
        use Rounding::*;
        // ln: 161 035.000 000 83 steps, just above a value.
        let get = |mode| fx_ln(764_941, 16, mode);
        assert_eq!(get(Floor), Some(161_034));
        assert_eq!(get(Trunc), Some(161_034));
        assert_eq!(get(Ceil), Some(161_036));
        assert_eq!(get(NearestTiesEven), Some(161_035));
        // log2: 315 681.999 999 31 steps, just below a value.
        let get = |mode| fx_log2(1_847_221, 16, mode);
        assert_eq!(get(Floor), Some(315_681));
        assert_eq!(get(Ceil), Some(315_683));
        assert_eq!(get(NearestTiesAway), Some(315_682));
        // ln: 306 289.500 000 06 steps, just above the middle of two
        // values; the three nearest modes take the lower one.
        let get = |mode| fx_ln(7_017_810, 16, mode);
        for mode in [NearestTiesAway, NearestTiesEven, NearestTiesUp] {
            assert_eq!(get(mode), Some(306_289));
        }
        assert_eq!(get(Floor), Some(306_289));
        assert_eq!(get(Ceil), Some(306_290));
        // Dec32<4>, ln: 87 160.000 000 11 steps.
        let get = |mode| dec_ln(60_997_313, 4, mode);
        assert_eq!(get(Floor), Some(87_159));
        assert_eq!(get(Ceil), Some(87_161));
        assert_eq!(get(NearestTiesUp), Some(87_160));
    }

    #[test]
    fn kernel_is_exact_on_powers_of_two() {
        for e in 0..31 {
            assert_eq!(log2_int(1 << e), (e as u64) << 59);
        }
    }

    #[test]
    fn error_allowance_is_pinned() {
        assert_eq!(LOG_ERR, 5);
    }

    /// `log_scaled` on a power of two with a chosen offset: the value is
    /// `±mag * mant / 2^(59 + shift)` for any `mag` we like.
    fn scaled(neg: bool, mag: u64, mant: u64, shift: u32, mode: Rounding) -> Option<i32> {
        // log2_int(2^31 - ...) is not available exactly; use a = 2^30.
        let log = 30u64 << 59;
        let off = if neg { log + mag } else { log - mag };
        log_scaled(1 << 30, off, mant, shift, mode)
    }

    #[test]
    fn rounding_follows_the_mode() {
        // mant = 2^63 and shift = 24: one step is 2^20 units of the
        // logarithm, far more than the allowance. The value is ±eighths/8.
        let v = |neg, eighths: u64, mode| scaled(neg, eighths << 17, 1 << 63, 24, mode);
        // eighths, then the results for + and - in MODES order: Floor,
        // Ceil, Trunc, TiesAway, TiesEven, TiesUp.
        let cases: [(u64, [i32; 6], [i32; 6]); 5] = [
            (20, [2, 3, 2, 3, 2, 3], [-3, -2, -2, -3, -2, -2]),
            (28, [3, 4, 3, 4, 4, 4], [-4, -3, -3, -4, -4, -3]),
            (19, [2, 3, 2, 2, 2, 2], [-3, -2, -2, -2, -2, -2]),
            (21, [2, 3, 2, 3, 3, 3], [-3, -2, -2, -3, -3, -3]),
            (3, [0, 1, 0, 0, 0, 0], [-1, 0, 0, 0, 0, 0]),
        ];
        for (eighths, pos, neg) in cases {
            for (i, mode) in MODES.into_iter().enumerate() {
                assert_eq!(
                    v(false, eighths, mode),
                    Some(pos[i]),
                    "+{eighths}/8 {mode:?}"
                );
                assert_eq!(
                    v(true, eighths, mode),
                    Some(neg[i]),
                    "-{eighths}/8 {mode:?}"
                );
            }
        }
        // One unit either side of a tie decides it, in every nearest mode.
        let w = |neg, mag: u64, mode| scaled(neg, mag, 1 << 63, 24, mode);
        for mode in [
            Rounding::NearestTiesAway,
            Rounding::NearestTiesEven,
            Rounding::NearestTiesUp,
        ] {
            let tie = 5u64 << 19; // 2.5 steps
            assert_eq!(w(false, tie - 1, mode), Some(2), "{mode:?}");
            assert_eq!(w(false, tie + 1, mode), Some(3), "{mode:?}");
            assert_eq!(w(true, tie - 1, mode), Some(-2), "{mode:?}");
            assert_eq!(w(true, tie + 1, mode), Some(-3), "{mode:?}");
        }
    }

    /// The directed modes round an end of the error interval, `LOG_ERR`
    /// units wide on each side: a value closer than that to an integer is
    /// rounded outward, one further is not.
    #[test]
    fn directed_modes_round_the_interval() {
        use Rounding::*;
        // mant = 2^63 and shift = 54: one step is 2^50 units.
        let k = 7i64 << 50;
        let v = |neg, mag, mode| scaled(neg, mag, 1 << 63, 54, mode);
        for (j, floor, ceil) in [
            (0i64, 6, 8),
            (4, 6, 8),
            (5, 7, 8),
            (6, 7, 8),
            (-4, 6, 8),
            (-5, 6, 7),
            (-6, 6, 7),
        ] {
            let mag = (k + j) as u64;
            assert_eq!(v(false, mag, Floor), Some(floor), "floor +7 {j:+}");
            assert_eq!(v(false, mag, Ceil), Some(ceil), "ceil +7 {j:+}");
            assert_eq!(v(true, mag, Ceil), Some(-floor), "ceil -7 {j:+}");
            assert_eq!(v(true, mag, Floor), Some(-ceil), "floor -7 {j:+}");
            // Towards zero: the lower magnitude.
            assert_eq!(v(false, mag, Trunc), Some(floor), "trunc +7 {j:+}");
            assert_eq!(v(true, mag, Trunc), Some(-floor), "trunc -7 {j:+}");
        }
        // Around zero: the interval contains zero up to LOG_ERR units.
        for (mag, floor, ceil) in [(1u64, -1, 1), (4, -1, 1), (5, 0, 1), (6, 0, 1)] {
            assert_eq!(v(false, mag, Floor), Some(floor), "floor +{mag}");
            assert_eq!(v(false, mag, Ceil), Some(ceil), "ceil +{mag}");
            assert_eq!(v(false, mag, Trunc), Some(0), "trunc +{mag}");
            assert_eq!(v(true, mag, Ceil), Some(-floor), "ceil -{mag}");
            assert_eq!(v(true, mag, Floor), Some(-ceil), "floor -{mag}");
            assert_eq!(v(true, mag, Trunc), Some(0), "trunc -{mag}");
        }
    }

    #[test]
    fn results_outside_i32_are_none() {
        use Rounding::*;
        // mant = 2^63 and shift = 32: one step is 2^28 units, and 2^59
        // units are 2^31 steps.
        let v = |neg, mag, mode| scaled(neg, mag, 1 << 63, 32, mode);
        let top = 1u64 << 59;
        for mode in MODES {
            assert_eq!(v(false, top + (5 << 28), mode), None, "{mode:?}");
            assert_eq!(v(true, top + (5 << 28), mode), None, "{mode:?}");
        }
        // 2^31 is not a value: only the modes that round below it answer.
        assert_eq!(v(false, top, Floor), Some(i32::MAX));
        assert_eq!(v(false, top, Trunc), Some(i32::MAX));
        assert_eq!(v(false, top, Ceil), None);
        assert_eq!(v(false, top, NearestTiesAway), None);
        assert_eq!(v(false, top, NearestTiesEven), None);
        assert_eq!(v(false, top, NearestTiesUp), None);
        // -2^31 is one.
        assert_eq!(v(true, top, NearestTiesAway), Some(i32::MIN));
        assert_eq!(v(true, top, NearestTiesEven), Some(i32::MIN));
        assert_eq!(v(true, top, NearestTiesUp), Some(i32::MIN));
        assert_eq!(v(true, top, Ceil), Some(i32::MIN + 1));
        assert_eq!(v(true, top, Trunc), Some(i32::MIN + 1));
        assert_eq!(v(true, top, Floor), None);
        assert_eq!(v(true, top - 6, Floor), Some(i32::MIN));
        // Half a step below 2^31.
        let half = top - (1 << 27);
        assert_eq!(v(false, half, Floor), Some(i32::MAX));
        assert_eq!(v(false, half, NearestTiesAway), None);
        assert_eq!(v(false, half - 1, NearestTiesAway), Some(i32::MAX));
        assert_eq!(v(false, half, NearestTiesEven), None);
        // Half a step below -2^31 in magnitude... above -2^31 - 1/2.
        let past = top + (1 << 27);
        assert_eq!(v(true, past, NearestTiesUp), Some(i32::MIN));
        assert_eq!(v(true, past, NearestTiesAway), None);
        assert_eq!(v(true, past - 1, NearestTiesAway), Some(i32::MIN));
    }

    #[test]
    fn exact_points() {
        for mode in MODES {
            // log2 of powers of two, both formats, both directions.
            for f in 0..=30u32 {
                for e in 0..31u32 {
                    let want = (e as i64 - f as i64) << f;
                    assert_eq!(fx_log2(1 << e, f, mode), exact(want), "fx_log2 2^{e} F={f}");
                }
                assert_eq!(fx_ln(1 << f, f, mode), Some(0));
                assert_eq!(fx_log10(1 << f, f, mode), Some(0));
                for k in 0..10u32 {
                    let Some(raw) = 10i32.pow(k).checked_mul(1 << f) else {
                        continue;
                    };
                    if (raw >> f) as u32 != 10u32.pow(k) {
                        continue;
                    }
                    assert_eq!(
                        fx_log10(raw, f, mode),
                        exact((k as i64) << f),
                        "fx_log10 10^{k} F={f}"
                    );
                }
            }
            for d in 0..=9usize {
                let scale = 10i64.pow(d as u32);
                assert_eq!(dec_ln(scale as i32, d, mode), Some(0));
                for k in 0..10u32 {
                    let want = (k as i64 - d as i64) * scale;
                    assert_eq!(
                        dec_log10(10i32.pow(k), d, mode),
                        exact(want),
                        "dec_log10 10^{k} D={d}"
                    );
                }
                for k in 0..31i64 {
                    let raw = scale << k;
                    if raw <= i32::MAX as i64 {
                        assert_eq!(
                            dec_log2(raw as i32, d, mode),
                            exact(k * scale),
                            "dec_log2 2^{k} D={d}"
                        );
                    }
                }
                for k in 1..=d as u32 {
                    // 2^-k = 5^k * 10^(d - k) / 10^d.
                    let raw = 5i64.pow(k) * 10i64.pow(d as u32 - k);
                    assert_eq!(
                        dec_log2(raw as i32, d, mode),
                        exact(-(k as i64) * scale),
                        "dec_log2 2^-{k} D={d}"
                    );
                }
            }
        }
    }

    /// Documented behaviour: `ln(1 + k * step)` is `k - k^2 * step / 2`
    /// steps, closer to the integer `k` than the allowance for the smallest
    /// `k` in the three finest formats. The directed modes then round
    /// outward (still within the bound); everywhere else they are exact.
    #[test]
    fn ln_beside_one_steps_outward_in_the_finest_formats() {
        use Rounding::*;
        // (one, k range that steps outward, ln as a function of raw)
        let fx = |f: u32| move |raw: i32, m| fx_ln(raw, f, m);
        let dec = |d: usize| move |raw: i32, m| dec_ln(raw, d, m);
        let check = |one: i32, outward: i32, ln: &dyn Fn(i32, Rounding) -> Option<i32>| {
            for k in 1..=8 {
                // True values: k - tiny and -k - tiny.
                let (up, down) = (one + k, one - k);
                for m in [NearestTiesAway, NearestTiesEven, NearestTiesUp] {
                    assert_eq!(ln(up, m), Some(k), "{one} +{k} {m:?}");
                    assert_eq!(ln(down, m), Some(-k), "{one} -{k} {m:?}");
                }
                assert_eq!(ln(up, Floor), Some(k - 1), "{one} +{k}");
                assert_eq!(ln(up, Trunc), Some(k - 1), "{one} +{k}");
                assert_eq!(ln(down, Floor), Some(-k - 1), "{one} -{k}");
                let step = (k <= outward) as i32;
                assert_eq!(ln(up, Ceil), Some(k + step), "{one} +{k}");
                assert_eq!(ln(down, Ceil), Some(-k + step), "{one} -{k}");
                assert_eq!(ln(down, Trunc), Some(-k + step), "{one} -{k}");
            }
        };
        check(1 << 30, 3, &fx(30));
        check(1 << 29, 1, &fx(29));
        check(1 << 28, 0, &fx(28));
        check(1_000_000_000, 3, &dec(9));
        check(100_000_000, 0, &dec(8));
    }

    #[test]
    fn non_positive_arguments_have_no_logarithm() {
        for mode in MODES {
            for raw in [0, -1, -1000, i32::MIN] {
                for f in [0, 16, 30] {
                    assert_eq!(fx_ln(raw, f, mode), None);
                    assert_eq!(fx_log2(raw, f, mode), None);
                    assert_eq!(fx_log10(raw, f, mode), None);
                }
                for d in [0, 4, 9] {
                    assert_eq!(dec_ln(raw, d, mode), None);
                    assert_eq!(dec_log2(raw, d, mode), None);
                    assert_eq!(dec_log10(raw, d, mode), None);
                }
            }
            assert_eq!(dec_ln(5, 10, mode), None);
            assert_eq!(dec_log2(5, 10, mode), None);
            assert_eq!(dec_log10(5, 10, mode), None);
        }
    }
}
