//! Exponentials in base 2, e and 10 on the 64-bit types: the method of
//! `exp.rs` on integers twice as wide. One kernel for `2^f` with a 128-bit
//! mantissa, an argument reduction by a single 64-bit by 128-bit product,
//! and one rounding with an explicit error bound. See
//! `docs/math/wide-exp.md` for the derivation of the bound.

use crate::Rounding;
use crate::convert::at;
use crate::wide::U128;

/// The value `hi * 2^64 + lo`.
const fn w(hi: u64, lo: u64) -> U128 {
    U128 { hi, lo }
}

const ZERO: U128 = w(0, 0);

/// `round(2^(i/32) * 2^126)` for `i` in `0..32`.
const EXP2_TABLE: [U128; 32] = [
    w(0x4000000000000000, 0x0000000000000000),
    w(0x4166c34c5615d0eb, 0x9f1523ada3290600),
    w(0x42d561b3e6243d8a, 0x62e4adc610aa60d9),
    w(0x444c0740496d4293, 0xaefc6bb64c633ab1),
    w(0x45cae0f1f545eb73, 0x7df23143ac529e48),
    w(0x47521cc5a2e6a9e0, 0x16e00a2643c1ea63),
    w(0x48e1e9b9d588e19b, 0x07eb6c70572d64ec),
    w(0x4a7a77d47f7b84b0, 0x97457d6892a8ef2a),
    w(0x4c1bf828c6dc54b7, 0xa356918c17217b7b),
    w(0x4dc69cdceaa72a9c, 0x51540bd151e61f90),
    w(0x4f7a993048d088d6, 0xd0488f84f5dcfee9),
    w(0x513821818624b40c, 0x4dbd0277c067ef54),
    w(0x52ff6b54d8a89c75, 0x0e5ebfb10b88380e),
    w(0x54d0ad5a753e077c, 0x2a0f12761a98fd3a),
    w(0x56ac1f752150a563, 0x24c054647acd1762),
    w(0x5891fac0e95612c7, 0xc3e81bf4b690aec7),
    w(0x5a827999fcef3242, 0x2cbec4d9baa55f50),
    w(0x5c7dd7a3b17dcf74, 0x8dc3cbbc2b35b2d1),
    w(0x5e8451cfac061b5f, 0x54408fdb3687d7bd),
    w(0x6096266533384a2b, 0x3e22beacd28043db),
    w(0x62b39508aa836d6e, 0x9f156864b26ecf9c),
    w(0x64dcdec3371793d1, 0x4070fc950288b4bf),
    w(0x6712460a8fc24071, 0xf11ac1c7caf96377),
    w(0x69540ec8f895722d, 0x0912472be1ef2014),
    w(0x6ba27e656b4eb57a, 0x1cd345dcc8169fef),
    w(0x6dfddbcbed791baa, 0x9ec206ad4f14d532),
    w(0x70666f76154a7088, 0x832c4a8246e999e5),
    w(0x72dc8373be41a454, 0x0f2f47a5276dd876),
    w(0x75606373ee921c97, 0x6816bad9b8372a7d),
    w(0x77f25ccdee6d7ae5, 0xa32b0e7b4a46dc89),
    w(0x7a92be8a92436616, 0x3dce863d76cc07e2),
    w(0x7d41d96db915019d, 0x3e12dd8a18aebfe6),
];

/// `round((ln 2 / 32)^n / n! * 2^128)` for `n` in `1..=5`: the head of the
/// Taylor series of `2^(z/32) - 1`.
const EXP2_HEAD: [U128; 5] = [
    w(0x058b90bfbe8e7bcd, 0x5e4f1d9cc01f97b5),
    w(0x000f5fdeffc162c7, 0x54378b583764b9b0),
    w(0x00001c6b08d704a0, 0xbf8b33a762bb32bd),
    w(0x000000276556df74, 0x9cee539977c16a7e),
    w(0x000000002bb0ffcf, 0x14ce6220e2fed34a),
];

/// `round((ln 2 / 32)^n / n! * 2^104)` for `n` in `6..=12`: its tail.
const EXP2_TAIL: [u64; 7] = [
    0x2861225f0d8f0edf,
    0x001ffcbfc588b0c7,
    0x0000162c0223a5c8,
    0x0000000da929e9cb,
    0x0000000007933d45,
    0x000000000003d196,
    0x00000000000001c4,
];

/// `1 / 10^d` for `d` in `0..=18`, as `(mantissa, shift)`: the value is
/// `mantissa / 2^shift`, with `mantissa` in `[2^127, 2^128)` rounded to
/// nearest.
pub(crate) const INV_POW10: [(U128, u32); 19] = [
    (w(0x8000000000000000, 0x0000000000000000), 127),
    (w(0xcccccccccccccccc, 0xcccccccccccccccd), 131),
    (w(0xa3d70a3d70a3d70a, 0x3d70a3d70a3d70a4), 134),
    (w(0x83126e978d4fdf3b, 0x645a1cac083126e9), 137),
    (w(0xd1b71758e219652b, 0xd3c36113404ea4a9), 141),
    (w(0xa7c5ac471b478423, 0x0fcf80dc33721d54), 144),
    (w(0x8637bd05af6c69b5, 0xa63f9a49c2c1b110), 147),
    (w(0xd6bf94d5e57a42bc, 0x3d32907604691b4d), 151),
    (w(0xabcc77118461cefc, 0xfdc20d2b36ba7c3d), 154),
    (w(0x89705f4136b4a597, 0x31680a88f8953031), 157),
    (w(0xdbe6fecebdedd5be, 0xb573440e5a884d1b), 161),
    (w(0xafebff0bcb24aafe, 0xf78f69a51539d749), 164),
    (w(0x8cbccc096f5088cb, 0xf93f87b7442e45d4), 167),
    (w(0xe12e13424bb40e13, 0x2865a5f206b06fba), 171),
    (w(0xb424dc35095cd80f, 0x538484c19ef38c94), 174),
    (w(0x901d7cf73ab0acd9, 0x0f9d37014bf60a10), 177),
    (w(0xe69594bec44de15b, 0x4c2ebe687989a9b4), 181),
    (w(0xb877aa3236a4b449, 0x09befeb9fad487c3), 184),
    (w(0x9392ee8e921d5d07, 0x3aff322e62439fcf), 187),
];

/// `log2(e) / 10^d`, in the same form.
const LOG2_E_POW10: [(U128, u32); 19] = [
    (w(0xb8aa3b295c17f0bb, 0xbe87fed0691d3e89), 127),
    (w(0x93bb62877cdff3c9, 0x653998a6ba7dcba1), 130),
    (w(0xec5f040bfaffec75, 0x6ec28dd790c945ce), 134),
    (w(0xbd18d009959989f7, 0x8bced7dfa7076b0b), 137),
    (w(0x97470cd477ae07f9, 0x3ca5797fb8d2bc09), 140),
    (w(0xf20b47ba59167328, 0x6108c265f484600e), 144),
    (w(0xc1a29fc8474528ed, 0x1a6d68519069e672), 147),
    (w(0x9ae87fd36c3753f0, 0xe1f120414054b85b), 150),
    (w(0xf7da661f138bb981, 0x6981cd3533bac092), 154),
    (w(0xc64851b276096134, 0x5467d75dc2fbcd41), 157),
    (w(0x9ea0415b91a11a90, 0x438645e49bfca434), 160),
    (w(0xfdcd355f4f682a80, 0x6c0a096dc66106ba), 164),
    (w(0xcb0a91190c535533, 0x89a1a1249eb40562), 167),
    (w(0xa26eda7a7042aa8f, 0xa14e1a83b2299de8), 170),
    (w(0x81f24861f3688872, 0xe771aecfc1bae4b9), 173),
    (w(0xcfea0d6985740d84, 0xa582b14c692b078f), 177),
    (w(0xa654d7879df67136, 0xeacef43d20ef393f), 180),
    (w(0x8510ac6c7e5ec0f8, 0xbbd8c3641a58fa99), 183),
    (w(0xd4e77a4730979b27, 0x92f46bd35d5b2a8e), 187),
];

/// `log2(10) / 10^d`, in the same form.
const LOG2_10_POW10: [(U128, u32); 19] = [
    (w(0xd49a784bcd1b8afe, 0x492bf6ff4dafdb4d), 126),
    (w(0xaa152d0970e2d598, 0x3a899265d7bfe2a4), 129),
    (w(0x8810f0d45a4f1146, 0x953adb84ac99821d), 132),
    (w(0xd9b4b486f6e4e870, 0xeec4926de0f59cfb), 136),
    (w(0xae2a2a059250b9f3, 0xf236db8b1a5e172f), 139),
    (w(0x8b54ee6adb73c7f6, 0x5b5f1608e1e4df59), 142),
    (w(0xdeee4a449252d98a, 0x2bcb56749ca1655b), 146),
    (w(0xb2583b6a0ea8ae08, 0x230911f6e3b45115), 149),
    (w(0x8eacfc54d886f1a0, 0x1c0741924fc37411), 152),
    (w(0xe447fa215a718299, 0xc6720283b2d2534f), 156),
    (w(0xb69ffb4de1f4687b, 0x05280202f5750f72), 159),
    (w(0x921995d7e7f6b9fc, 0x0420019bf790d928), 162),
    (w(0xe9c2895973245cc6, 0x6d00029325b48ea7), 166),
    (w(0xbb02077ac2837d6b, 0x8a666875b7c3a552), 169),
    (w(0x959b392f0202cabc, 0x6eb853915fcfb775), 172),
    (w(0xef5ec1e4d0047793, 0xe45a1f4effb2bf21), 176),
    (w(0xbf7f0183d99d2c76, 0x5048190bffc23281), 179),
    (w(0x9932679cae1756c5, 0x0d067a6fffce8ece), 182),
    (w(0xf51d729449bef13b, 0x480a5d7fffb0e47c), 186),
];

/// `10^n` for `n` in `0..=18`.
pub(crate) const POW10: [u64; 19] = [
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
    10_000_000_000,
    100_000_000_000,
    1_000_000_000_000,
    10_000_000_000_000,
    100_000_000_000_000,
    1_000_000_000_000_000,
    10_000_000_000_000_000,
    100_000_000_000_000_000,
    1_000_000_000_000_000_000,
];

/// Bound on the error of the value handed to the final rounding, in its
/// own units: that value is at least 2^125, so the bound is a relative
/// 2^-97. Derived: below 2^27 + 47 units of 2^-126 on the mantissa, which
/// the scaling does not enlarge, and one for the truncation of the scaled
/// product; the constant is twice that.
const WIDE_ERR: U128 = w(0, 1 << 28);

/// `2^f * 2^126` for `f = frac / 2^128` in `[0, 1)`: within 2^27 of the
/// true value, which lies in `[2^126, 2^127)`. Exact for `frac == 0`. The
/// early returns are unreachable: every index is in range.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "n > 0 in each loop; q is below the sum of the tail coefficients, itself below 2^62"
)]
pub(crate) const fn exp2_frac(frac: U128) -> U128 {
    // f = i/32 + z/(32 * 2^128): the table gives 2^(i/32), the polynomial
    // p = 2^(z/32) - 1 as a fraction of 2^128.
    let i = (frac.hi >> 59) as usize;
    let z = frac.shl(5);
    // The terms of degree 6 to 12 are below 2^-42 together: they are
    // summed on 64 bits, in units of 2^-104, with the high limb of z.
    let mut q = 0u64;
    let mut n = EXP2_TAIL.len();
    while n > 0 {
        n -= 1;
        let Some(c) = at(&EXP2_TAIL, n) else {
            return ZERO;
        };
        q = c + U128::mul(q, z.hi).hi;
    }
    // The same sum in units of 2^-128, then the terms of degree 5 to 1.
    // p stays below the sum of the coefficients, below 2^123.
    let mut p = w(q >> 40, q << 24).mul_high(z);
    let mut n = EXP2_HEAD.len();
    while n > 0 {
        n -= 1;
        let Some(c) = at(&EXP2_HEAD, n) else {
            return ZERO;
        };
        p = p.add(c).mul_high(z);
    }
    let Some(t) = at(&EXP2_TABLE, i) else {
        return ZERO;
    };
    // t < 2^127 and t * p / 2^128 is below 2^122.
    t.add(t.mul_high(p))
}

/// Split `t = ±mag * mant / 2^shift` into `floor(t)` and the fraction of
/// `t` as a multiple of 2^-128, truncated. `shift` is in `126..=190`. An
/// integer part above 1000 in magnitude is returned as ±1000: every caller
/// leaves the range far below that. For a negative `t` the fraction is one
/// unit short when the product is an exact multiple of 2^-128; the error
/// bound counts it.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "the high half of a 64-bit product is at most 2^64 - 2, so the carry fits; shift is in 126..=190, so each shift count is taken in the branch where it is in range; whole <= 1000"
)]
pub(crate) const fn exp2_reduce(neg: bool, mag: u64, mant: U128, shift: u32) -> (i64, U128) {
    // The product, below 2^192, as three limbs p2, p1, p0.
    let a = U128::mul(mag, mant.hi);
    let b = U128::mul(mag, mant.lo);
    let (p1, carry) = a.lo.overflowing_add(b.hi);
    let p2 = a.hi + carry as u64;
    let low = w(p1, b.lo);
    let int = w(p2, p1).shr(shift - 64);
    let frac = if shift > 128 {
        // Bits shift - 128 and above of the product, modulo 2^128: the
        // two parts have no bit in common.
        let s = shift - 128;
        low.shr(s).add(w(p2 << (64 - s), 0))
    } else if shift == 128 {
        low
    } else {
        low.shl(128 - shift)
    };
    if int.hi != 0 || int.lo > 1000 {
        return (if neg { -1000 } else { 1000 }, frac);
    }
    let whole = int.lo.cast_signed();
    if neg {
        // -(int + f) = -(int + 1) + (1 - f).
        (-whole - 1, w(!frac.hi, !frac.lo))
    } else {
        (whole, frac)
    }
}

/// `2^(k + frac / 2^128) * scale`, rounded per `mode`; `None` if the result
/// is above `i64::MAX`. See [`exp2_magnitude`].
pub(crate) const fn exp2_round(
    k: i64,
    frac: U128,
    scale: u64,
    exact: bool,
    mode: Rounding,
) -> Option<i64> {
    match exp2_magnitude(k, frac, scale, exact, mode) {
        Some(v) if v <= i64::MAX.cast_unsigned() => Some(v.cast_signed()),
        _ => None,
    }
}

/// `2^(k + frac / 2^128) * scale`, rounded per `mode`; `None` if the result
/// is above 2^63, the magnitude of the lowest value. `scale` is in
/// `1..2^63`. With `exact`, the exponent is the true one and `frac` is
/// zero: the result is correctly rounded. Otherwise the exponent is within
/// 2^-100 of the true one (132 * 2^-128 for the exponentials), and the
/// result is faithful: the directed modes round the lower or the upper end
/// of the error interval.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "scale is in 1..2^63, so d is in 1..=63; -129 <= k <= 63 after the two returns above, so 126 - d - k is in 0..=254"
)]
pub(crate) const fn exp2_magnitude(
    k: i64,
    frac: U128,
    scale: u64,
    exact: bool,
    mode: Rounding,
) -> Option<u64> {
    if k >= 64 {
        // At least 2^64 * (1 - 2^-97): above the range in every mode.
        return None;
    }
    if k <= -130 {
        // Positive and below 2^-65: under half a step.
        return Some(match mode {
            Rounding::Ceil => 1,
            _ => 0,
        });
    }
    // m * scale / 2^d, truncated, where 2^d is the power of two above the
    // scale: at least 2^125 and below 2^128. The result is wide divided by
    // 2^(126 - d - k).
    let m = exp2_frac(frac);
    let d = 64 - scale.leading_zeros();
    // The two parts have no bit in common in the sum of the exact product;
    // the low one is truncated.
    let wide = U128::mul(m.hi, scale)
        .shl(64 - d)
        .add(U128::mul(m.lo, scale).shr(d));
    let err = if exact { ZERO } else { WIDE_ERR };
    // wide >= 2^125 > err.
    let wide = match mode {
        Rounding::Floor | Rounding::Trunc => wide.sub(err),
        Rounding::Ceil => wide.add(err),
        _ => wide,
    };
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "126 - d - k is in 0..=254, by the bounds on d and k"
    )]
    let places = (126 - d as i64 - k) as u32;
    let r = wide.shr_round(places, mode);
    if r.hi == 0 && r.lo <= 1 << 63 {
        Some(r.lo)
    } else {
        None
    }
}

/// The general path: `2^(raw * c) * scale`, for the constant
/// `c = mant / 2^shift`.
const fn exp2_scaled(raw: i64, mant: U128, shift: u32, scale: u64, mode: Rounding) -> Option<i64> {
    let (k, frac) = exp2_reduce(raw.is_negative(), raw.unsigned_abs(), mant, shift);
    exp2_round(k, frac, scale, false, mode)
}

/// `2^x` for `x = raw / 2^f`, as a raw value of the same format.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "f is the F of an Fx64, in 1..=62 in this branch: 2^f - 1 and 64 - f are positive"
)]
pub(crate) const fn fx_exp2(raw: i64, f: u32, mode: Rounding) -> Option<i64> {
    // The reduction is exact: the integer and fraction bits of the value.
    let frac = if f == 0 {
        0
    } else {
        // The low f bits of raw are the fraction, whatever its sign.
        (raw.cast_unsigned() & ((1 << f) - 1)) << (64 - f)
    };
    exp2_round(raw >> f, w(frac, 0), 1 << f, frac == 0, mode)
}

/// `e^x` for `x = raw / 2^f`.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "the constant shift is 127 and f, the F of an Fx64, is at most 62"
)]
pub(crate) const fn fx_exp(raw: i64, f: u32, mode: Rounding) -> Option<i64> {
    if raw == 0 {
        return Some(1 << f);
    }
    let (mant, shift) = LOG2_E_POW10[0];
    exp2_scaled(raw, mant, shift + f, 1 << f, mode)
}

/// `10^x` for `x = raw / 2^f`.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "f is the F of an Fx64, at most 62: 2^f - 1 fits an i64; p < 2^60, so p * 2^f fits a u128; the constant shift is 126"
)]
pub(crate) const fn fx_exp10(raw: i64, f: u32, mode: Rounding) -> Option<i64> {
    if raw >= 0 && raw & ((1 << f) - 1) == 0 {
        // A non-negative integer: 10^n * 2^f, exact when it fits.
        let n = (raw >> f).unsigned_abs();
        if n > 18 {
            return None;
        }
        #[expect(clippy::cast_possible_truncation, reason = "n <= 18 here")]
        return match at(&POW10, n as usize) {
            Some(p) if (p as u128) << f <= i64::MAX as u128 => Some((p << f).cast_signed()),
            _ => None,
        };
    }
    let (mant, shift) = LOG2_10_POW10[0];
    exp2_scaled(raw, mant, shift + f, 1 << f, mode)
}

/// `raw / scale` when `raw` is a multiple of `scale = 10^d`.
///
/// A multiple of `10^d` has at least `d` trailing zeros: any other value is
/// refused without a division, which a 32-bit target does in software. The
/// quotient is then confirmed by its product.
const fn whole(raw: i64, scale: u64, d: usize) -> Option<i64> {
    if (raw.trailing_zeros() as usize) < d {
        return None;
    }
    // The scale is at most 10^18: it keeps its value as an i64, and is
    // neither zero nor -1.
    let step = scale.cast_signed();
    match raw.checked_div(step) {
        // |n * step| <= |raw|: the product cannot wrap.
        Some(n) if n.wrapping_mul(step) == raw => Some(n),
        _ => None,
    }
}

/// `2^x` for `x = raw / 10^d`.
pub(crate) const fn dec_exp2(raw: i64, d: usize, mode: Rounding) -> Option<i64> {
    let (Some(scale), Some((mant, shift))) = (at(&POW10, d), at(&INV_POW10, d)) else {
        return None;
    };
    if let Some(n) = whole(raw, scale, d) {
        // An integer n: 2^n * 10^d, rounded from its exact value.
        return exp2_round(n, ZERO, scale, true, mode);
    }
    exp2_scaled(raw, mant, shift, scale, mode)
}

/// `e^x` for `x = raw / 10^d`.
pub(crate) const fn dec_exp(raw: i64, d: usize, mode: Rounding) -> Option<i64> {
    let (Some(scale), Some((mant, shift))) = (at(&POW10, d), at(&LOG2_E_POW10, d)) else {
        return None;
    };
    if raw == 0 {
        // The scale is at most 10^18: it keeps its value as an i64.
        return Some(scale.cast_signed());
    }
    exp2_scaled(raw, mant, shift, scale, mode)
}

/// `10^x` for `x = raw / 10^d`.
pub(crate) const fn dec_exp10(raw: i64, d: usize, mode: Rounding) -> Option<i64> {
    let (Some(scale), Some((mant, shift))) = (at(&POW10, d), at(&LOG2_10_POW10, d)) else {
        return None;
    };
    if let Some(n) = whole(raw, scale, d) {
        // An integer n: 10^(n + d). Exact when 0 <= n + d <= 18; above, out
        // of range; below, the general path rounds a value under 1/10.
        // d <= 18, an index of POW10.
        let e = n.saturating_add(d.cast_signed() as i64);
        if e > 18 {
            return None;
        }
        if e >= 0 {
            #[expect(clippy::cast_possible_truncation, reason = "0 <= e <= 18 here")]
            let index = e.unsigned_abs() as usize;
            // A power of ten below 2^63.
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

    /// The whole-number test against the remainder and the quotient it
    /// replaces: multiples, their neighbours, and values with enough
    /// trailing zeros that are not multiples.
    #[test]
    fn whole_is_the_exact_division() {
        assert_eq!(whole(300, 100, 2), Some(3));
        assert_eq!(whole(-300, 100, 2), Some(-3));
        assert_eq!(whole(0, 100, 2), Some(0));
        assert_eq!(whole(250, 100, 2), None);
        // Two trailing zeros, not a multiple of 100.
        assert_eq!(whole(104, 100, 2), None);
        assert_eq!(whole(i64::MIN, 1, 0), Some(i64::MIN));
        assert_eq!(whole(i64::MAX, 1, 0), Some(i64::MAX));
        for d in 0..19usize {
            let scale = 10u64.pow(d as u32);
            let step = scale as i64;
            for n in [0i64, 1, -1, 2, -7, 9, i64::MAX / step, i64::MIN / step] {
                let raw = n * step;
                assert_eq!(whole(raw, scale, d), Some(n), "{n} * 10^{d}");
                for v in [
                    raw.wrapping_add(1),
                    raw.wrapping_sub(1),
                    raw.wrapping_add(1 << d),
                    raw.wrapping_add(step / 5),
                ] {
                    let expected = (v % step == 0).then(|| v / step);
                    assert_eq!(whole(v, scale, d), expected, "{v}, 10^{d}");
                }
            }
            for v in [i64::MIN, i64::MAX, 1 << 62, -(1 << 40), 3 << 30] {
                let expected = (v % step == 0).then(|| v / step);
                assert_eq!(whole(v, scale, d), expected, "{v}, 10^{d}");
            }
        }
    }

    use crate::big::{self, Base, Big, FRAC, exp_ref, ln2, ln10};
    use std::cmp::Ordering;

    fn big(x: U128) -> Big {
        Big(std::vec![x.lo, x.hi]).shl(0)
    }

    const fn narrow(x: U128) -> u128 {
        ((x.hi as u128) << 64) | x.lo as u128
    }

    /// `round(x * 2^bits)` for a fixed-point real `x` below 1.
    fn round_at(x: &Big, bits: u32) -> u128 {
        x.add(&Big::from_u64(1).shl(FRAC - bits - 1))
            .shr(FRAC - bits)
            .low_u128()
    }

    #[test]
    fn table_is_two_to_the_i_over_32() {
        assert_eq!(EXP2_TABLE.len(), 32);
        for (i, &t) in EXP2_TABLE.iter().enumerate() {
            // 2^(i/32) = e^(i ln2 / 32), scaled by 2^126.
            let want = exp_ref(Base::Two, i as i64, 32, 1);
            assert_eq!(narrow(t), round_at(&want, 126), "entry {i}");
        }
    }

    #[test]
    fn polynomial_is_the_taylor_series() {
        // c_n = (ln2 / 32)^n / n!
        let step = ln2().div_u64(32);
        let mut c = Big::real(1);
        for n in 1..=12 {
            c = c.mul_real(&step).div_u64(n as u64);
            if n <= 5 {
                assert_eq!(narrow(EXP2_HEAD[n - 1]), round_at(&c, 128), "head {n}");
            } else {
                assert_eq!(EXP2_TAIL[n - 6] as u128, round_at(&c, 104), "tail {n}");
            }
        }
        // The bounds the kernel relies on.
        assert!(EXP2_TAIL.iter().sum::<u64>() < 1 << 62);
        assert!(EXP2_HEAD.iter().map(|&c| narrow(c)).sum::<u128>() < 1 << 123);
    }

    /// `mantissa / 2^shift` is the rounding of `c / 10^d` to 128
    /// significant bits, `c` being given through `num / den` (two reals):
    /// `|m * den * 10^d - num * 2^shift| <= den * 10^d / 2`.
    fn check_constants(name: &str, table: &[(U128, u32); 19], num: &Big, den: &Big) {
        for (d, &(m, shift)) in table.iter().enumerate() {
            assert!(m.hi >= 1 << 63, "{name}[{d}] is not normalised");
            assert!((126..=190).contains(&shift), "{name}[{d}] shift");
            let unit = den.mul_u64(10u64.pow(d as u32));
            let diff = unit.mul(&big(m)).abs_diff(&num.shl(shift));
            // Half a unit, plus the truncation of the reference.
            let bound = unit.shr(1).add(&Big::from_u64(1).shl(FRAC - 90));
            assert!(
                diff.cmp(&bound) != Ordering::Greater,
                "{name}[{d}] is not the nearest mantissa"
            );
        }
    }

    #[test]
    fn reduction_constants_are_rounded_to_nearest() {
        let one = Big::real(1);
        check_constants("INV_POW10", &INV_POW10, &one, &one);
        // log2(e) = 1 / ln 2 and log2(10) = ln 10 / ln 2.
        check_constants("LOG2_E_POW10", &LOG2_E_POW10, &one, &ln2());
        check_constants("LOG2_10_POW10", &LOG2_10_POW10, &ln10(), &ln2());
        for (n, &p) in POW10.iter().enumerate() {
            assert_eq!(p, 10u64.pow(n as u32));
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
    fn fractions() -> std::vec::Vec<U128> {
        let mut v = std::vec![w(0, 0), w(0, 1), w(u64::MAX, u64::MAX), w(u64::MAX, 0)];
        for i in 0..32u64 {
            for (h, l) in [
                (0, 0),
                (0, 1),
                (1, 0),
                (1 << 58, 0),
                ((1 << 59) - 1, 0),
                ((1 << 59) - 1, u64::MAX),
            ] {
                v.push(w((i << 59) + h, l));
            }
        }
        for b in 0..64 {
            v.push(w(1 << b, 0));
            v.push(w(0, 1 << b));
            v.push(w(u64::MAX << b, 0));
            v.push(w(u64::MAX, u64::MAX << b));
        }
        let mut s = 7;
        for _ in 0..20_000 {
            v.push(w(next(&mut s), next(&mut s)));
        }
        v
    }

    /// `|exp2_frac(frac) - 2^f * 2^126|` in units of 2^-126.
    fn kernel_error(frac: U128) -> u128 {
        // 2^f = e^(frac * ln2 / 2^128).
        let y = ln2().mul(&big(frac)).shr(128);
        let truth = big::exp_real(&y);
        let got = big(exp2_frac(frac)).shl(FRAC - 126);
        got.abs_diff(&truth).shr(FRAC - 126).low_u128()
    }

    #[test]
    fn kernel_error_is_within_its_bound() {
        assert_eq!(exp2_frac(ZERO), w(1 << 62, 0));
        let mut worst = 0;
        for frac in fractions() {
            let m = narrow(exp2_frac(frac));
            assert!((1 << 126..1 << 127).contains(&m), "{frac:?}");
            worst = worst.max(kernel_error(frac));
        }
        // The derivation gives 2^27 units; the measured worst case is
        // recorded in docs/math/wide-exp.md and must not grow past it.
        assert!(worst <= 1 << 27, "worst kernel error {worst}");
        std::println!(
            "worst kernel error: {worst} units of 2^-126 (2^{:.1})",
            (worst as f64).log2()
        );
    }

    /// `|m - 2^(t - k) * 2^126|` in units of 2^-126, where `(k, m)` is what
    /// the general path computes for the argument `raw` and `t` is the
    /// true exponent `raw * log2(base) / den`.
    fn mantissa_error(base: Base, raw: i64, den: u64, mant: U128, shift: u32) -> Option<u128> {
        let (k, frac) = exp2_reduce(raw < 0, raw.unsigned_abs(), mant, shift);
        if !(-129..64).contains(&k) {
            return None;
        }
        // base^(raw / den) = 2^t, scaled to the units of the mantissa.
        let truth = exp_ref(base, raw, den, 1);
        let truth = if k >= 0 {
            truth.shr(k as u32)
        } else {
            truth.shl((-k) as u32)
        };
        let got = big(exp2_frac(frac)).shl(FRAC - 126);
        Some(got.abs_diff(&truth).shr(FRAC - 126).low_u128())
    }

    #[test]
    fn mantissa_error_is_within_its_bound() {
        let mut s = 2024;
        let mut worst = 0;
        let mut measured = 0u32;
        let mut sample = |base: Base, den: u64, mant: U128, shift: u32, s: &mut u64| {
            // Arguments with an exponent in (-129, 64): |x| below
            // 128 / log2(base), or the whole range.
            let log2_base = match base {
                Base::Two => 1,
                Base::E => 1,
                Base::Ten => 3,
            };
            let span = (128 * den as u128 / log2_base).min(i64::MAX as u128) as u64;
            for i in 0..300 {
                let mag = (next(s) % span.max(1)) as i64 >> (next(s) % 8);
                let raw = if i % 2 == 0 { mag } else { -mag };
                if let Some(e) = mantissa_error(base, raw, den, mant, shift) {
                    worst = worst.max(e);
                    measured += 1;
                }
            }
        };
        for f in 0..=62 {
            let den = 1u64 << f;
            let (m, sh) = LOG2_E_POW10[0];
            sample(Base::E, den, m, sh + f, &mut s);
            let (m, sh) = LOG2_10_POW10[0];
            sample(Base::Ten, den, m, sh + f, &mut s);
        }
        for d in 0..19 {
            let den = 10u64.pow(d as u32);
            let (m, sh) = INV_POW10[d];
            sample(Base::Two, den, m, sh, &mut s);
            let (m, sh) = LOG2_E_POW10[d];
            sample(Base::E, den, m, sh, &mut s);
            let (m, sh) = LOG2_10_POW10[d];
            sample(Base::Ten, den, m, sh, &mut s);
        }
        assert!(measured > 30_000, "only {measured} arguments in range");
        // The derivation gives 2^27 (kernel) + 47 (reduced argument) units.
        // The scaling does not enlarge the error and adds one; WIDE_ERR is
        // twice that.
        assert!(worst <= (1 << 27) + 47, "worst mantissa error {worst}");
        assert_eq!(narrow(WIDE_ERR), 2 << 27);
        std::println!(
            "worst mantissa error: {worst} units of 2^-126 (2^{:.1})",
            (worst as f64).log2()
        );
    }

    #[test]
    fn reduce_splits_the_product() {
        let mut s = 99;
        for _ in 0..20_000 {
            let mag = next(&mut s) >> (next(&mut s) % 64);
            let mant = w(next(&mut s) | (1 << 63), next(&mut s));
            let shift = 126 + (next(&mut s) % 65) as u32;
            // The product on 192 bits, by the reference.
            let prod = Big::from_u64(mag).mul(&big(mant));
            let int = prod.shr(shift);
            let rest = prod.sub(&int.shl(shift));
            // The fraction on 128 bits, truncated.
            let frac = rest.shl(192).shr(shift + 64).low_u128();
            let (k, f) = exp2_reduce(false, mag, mant, shift);
            let (kn, fn_) = exp2_reduce(true, mag, mant, shift);
            if int.bits() > 64 || int.low_u128() > 1000 {
                assert_eq!((k, kn), (1000, -1000));
                continue;
            }
            let int = int.low_u128() as i64;
            assert_eq!((k, narrow(f)), (int, frac), "+{mag} * {mant:?} >> {shift}");
            assert_eq!(
                (kn, narrow(fn_)),
                (-int - 1, !frac),
                "-{mag} * {mant:?} >> {shift}"
            );
        }
        // Exact products, at the three kinds of shift.
        assert_eq!(exp2_reduce(false, 3, w(1 << 63, 0), 127), (3, ZERO));
        assert_eq!(
            exp2_reduce(false, 3, w(1 << 63, 0), 128),
            (1, w(1 << 63, 0))
        );
        assert_eq!(
            exp2_reduce(true, 3, w(1 << 63, 0), 128),
            (-2, w((1 << 63) - 1, u64::MAX))
        );
        assert_eq!(exp2_reduce(false, 3, w(1 << 63, 0), 126), (6, ZERO));
        assert_eq!(
            exp2_reduce(false, 3, w(1 << 63, 0), 130),
            (0, w(3 << 61, 0))
        );
        assert_eq!(exp2_reduce(false, 5, w(1 << 63, 0), 190), (0, w(10, 0)));
        // A negative exact integer is one unit short of it, from below.
        assert_eq!(
            exp2_reduce(true, 3, w(1 << 63, 0), 127),
            (-4, w(u64::MAX, u64::MAX))
        );
        assert_eq!(exp2_reduce(false, 0, w(u64::MAX, u64::MAX), 190), (0, ZERO));
        // Out of every range.
        assert_eq!(exp2_reduce(false, u64::MAX, w(u64::MAX, 0), 126).0, 1000);
        assert_eq!(exp2_reduce(true, 1 << 40, w(1 << 63, 0), 127).0, -1000);
        assert_eq!(exp2_reduce(true, 1001, w(1 << 63, 0), 127).0, -1000);
        assert_eq!(exp2_reduce(true, 1000, w(1 << 63, 0), 127).0, -1001);
    }

    /// The magnitude 2^63, of the lowest value only, is returned by the
    /// kernel and refused for a positive result.
    #[test]
    fn magnitude_of_the_lowest_value() {
        use Rounding::*;
        let top = w(u64::MAX, u64::MAX);
        for mode in [
            Floor,
            Ceil,
            Trunc,
            NearestTiesAway,
            NearestTiesEven,
            NearestTiesUp,
        ] {
            for (k, scale) in [(63, 1), (1, 1 << 62), (33, 1 << 30)] {
                assert_eq!(exp2_magnitude(k, ZERO, scale, true, mode), Some(1 << 63));
                assert_eq!(exp2_round(k, ZERO, scale, true, mode), None);
            }
            assert_eq!(
                exp2_magnitude(62, ZERO, 1, true, mode),
                Some(1 << 62),
                "{mode:?}"
            );
            // Within the allowance of 2^63, below it and above it: the
            // nearest modes reach it, and the upper end of the interval
            // leaves the range.
            let below = match mode {
                Floor | Trunc => Some((1 << 63) - 1),
                Ceil => None,
                _ => Some(1 << 63),
            };
            assert_eq!(exp2_magnitude(62, top, 1, false, mode), below);
            let above = match mode {
                Floor | Trunc => Some((1 << 63) - 1),
                Ceil => None,
                _ => Some(1 << 63),
            };
            assert_eq!(exp2_magnitude(63, w(0, 5), 1, false, mode), above);
            assert_eq!(exp2_magnitude(64, ZERO, 1, true, mode), None);
        }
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
        let s = Some;
        let rows: [(i64, u64, [Option<i64>; 6]); 14] = [
            (0, 1, [s(1); 6]),
            (3, 5, [s(40); 6]),
            (-1, 5, [s(2), s(3), s(2), s(3), s(2), s(3)]), // 2.5
            (-1, 7, [s(3), s(4), s(3), s(4), s(4), s(4)]), // 3.5
            (-2, 5, [s(1), s(2), s(1), s(1), s(1), s(1)]), // 1.25
            (-2, 7, [s(1), s(2), s(1), s(2), s(2), s(2)]), // 1.75
            (-1, 1, [s(0), s(1), s(0), s(1), s(0), s(1)]), // 0.5
            (-129, 1, [s(0), s(1), s(0), s(0), s(0), s(0)]),
            (-63, 1 << 62, [s(0), s(1), s(0), s(1), s(0), s(1)]), // 0.5
            (-64, 1 << 62, [s(0), s(1), s(0), s(0), s(0), s(0)]),
            (-130, 1 << 62, [s(0), s(1), s(0), s(0), s(0), s(0)]),
            (62, 1, [s(1 << 62); 6]),
            (0, 1 << 62, [s(1 << 62); 6]),
            (63, 1, [None; 6]),
        ];
        for (k, scale, want) in rows {
            for (mode, w) in M.into_iter().zip(want) {
                assert_eq!(
                    exp2_round(k, ZERO, scale, true, mode),
                    w,
                    "2^{k} * {scale} {mode:?}"
                );
            }
        }
        let five = w(0, 5);
        let top = w(u64::MAX, u64::MAX);
        for mode in M {
            assert_eq!(exp2_round(64, ZERO, 1, false, mode), None);
            assert_eq!(exp2_round(1, ZERO, 1 << 62, true, mode), None);
            assert_eq!(exp2_round(i64::MAX, five, 1, false, mode), None);
            assert_eq!(
                exp2_round(i64::MIN, five, 1, false, mode),
                Some((mode == Ceil) as i64)
            );
            // A scale that is not a power of two, at the top of the range.
            let e18 = 1_000_000_000_000_000_000;
            assert_eq!(
                exp2_round(3, ZERO, e18, true, mode),
                Some(8 * e18.cast_signed())
            );
            assert_eq!(exp2_round(4, ZERO, e18, true, mode), None);
        }
        // Inexact: the directed modes step outward by the error bound.
        // 2^63 * (1 - tiny) with scale 1: Floor gives MAX, the others
        // overflow.
        assert_eq!(exp2_round(62, top, 1, false, Floor), Some(i64::MAX));
        assert_eq!(exp2_round(62, top, 1, false, Ceil), None);
        assert_eq!(exp2_round(62, top, 1, false, NearestTiesEven), None);
        // An inexact exponent whose approximation is exactly 8 * 2^50:
        // Floor steps below it, Ceil above, nearest keeps it.
        let v = 8 << 50;
        assert_eq!(exp2_round(3, ZERO, 1 << 50, false, Floor), Some(v - 1));
        assert_eq!(exp2_round(3, ZERO, 1 << 50, false, Trunc), Some(v - 1));
        assert_eq!(exp2_round(3, ZERO, 1 << 50, false, Ceil), Some(v + 1));
        assert_eq!(
            exp2_round(3, ZERO, 1 << 50, false, NearestTiesAway),
            Some(v)
        );
    }
}
