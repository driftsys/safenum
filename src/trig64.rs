//! Sine and cosine on 64 bits: the argument is reduced by a multiple of
//! pi/2 with a 192-bit inverse of pi, and the result is a series in the
//! square of the rest, on two limbs. See `docs/math/wide-trig.md` for the
//! derivation of the bound.

use crate::Rounding;
use crate::convert::at;
use crate::trig::{poly, sat_sub};
use crate::wide::U128;

const fn w(hi: u64, lo: u64) -> U128 {
    U128 { hi, lo }
}

const ZERO: U128 = w(0, 0);

/// `2 / pi * 2^256`, rounded down, the most significant limb first.
const TWO_OVER_PI: [u64; 4] = [
    0xa2f9836e4e441529,
    0xfc2757d1f534ddc0,
    0xdb6295993c439041,
    0xfe5163abdebbc561,
];
/// `2 / (pi * 10^d) * 2^192`, rounded down, for `d` in `0..=18`, the most
/// significant limb first.
const TWO_OVER_PI_POW10: [[u64; 3]; 19] = [
    [0xa2f9836e4e441529, 0xfc2757d1f534ddc0, 0xdb6295993c439041],
    [0x104c26be3b06ceea, 0x99372261cbb87c93, 0x4923755c1fa05b39],
    [0x01a1371305e714b1, 0x0f52503cfac5a60e, 0xba838bbc6990091f],
    [0x0029b8b51a30b544, 0xe7eea19fb2ad5d67, 0xdf738df93dc19a83],
    [0x00042c121c381220, 0x7d97dcf65eaaefbd, 0x96585aff52f9c2a6],
    [0x00006ace9c6c01d0, 0x0c8f2fb23caab192, 0xf56f3c4cbb7f6043],
    [0x00000aae42d799c8, 0x014184c5061111c1, 0xe557ec6e12bff006],
    [0x000001116d158f60, 0xccecf3ad4d681b60, 0x3088cad7ceaccb33],
    [0x0000001b57b55b23, 0x47b14b91548a6923, 0x380dade26177adeb],
    [0x00000002bbf8891d, 0x20c4edf4eedaa41d, 0x1f34916370259164],
    [0x0000000045ff40e9, 0x5013b1654b15dd36, 0x1cb874f05803c1bd],
    [0x0000000006ffece4, 0x219b91bd544efc85, 0x6945a54b3c00602c],
    [0x0000000000b3314a, 0x035c5b5fbba17fa6, 0xf0ed5d5452ccd66a],
    [0x000000000011eb54, 0x33893c565f90265d, 0x7e7e22eed5147bd7],
    [0x000000000001cabb, 0x9ec0ec6f098e6a3c, 0x8ca636b17bb53f95],
    [0x0000000000002ddf, 0x8fe017a4b427d76c, 0x7477057825f8865b],
    [0x0000000000000496, 0x5b30025d45372f24, 0x720be6f26a3273d5],
    [0x0000000000000075, 0x6f84cd0953b8b7ea, 0x0b6797183dd1d862],
    [0x000000000000000b, 0xbe5a1480eec5abfd, 0xcdf0c24f3961c8d6],
];
/// `2^192 / 10^d`, rounded down, for `d` in `0..=18`, the most significant
/// limb first: the inverse of the scale, for the turns of a decimal. The
/// entry of `d = 0` stands for `2^192 - 1` and is never used: a whole
/// number of turns is exact.
pub(crate) const INV_POW10: [[u64; 3]; 19] = [
    [0xffffffffffffffff, 0xffffffffffffffff, 0xffffffffffffffff],
    [0x1999999999999999, 0x9999999999999999, 0x9999999999999999],
    [0x028f5c28f5c28f5c, 0x28f5c28f5c28f5c2, 0x8f5c28f5c28f5c28],
    [0x004189374bc6a7ef, 0x9db22d0e56041893, 0x74bc6a7ef9db22d0],
    [0x00068db8bac710cb, 0x295e9e1b089a0275, 0x25460aa64c2f837b],
    [0x0000a7c5ac471b47, 0x84230fcf80dc3372, 0x1d53cddd6e04c059],
    [0x000010c6f7a0b5ed, 0x8d36b4c7f3493858, 0x3621fafc8b0079a2],
    [0x000001ad7f29abca, 0xf485787a6520ec08, 0xd23699194119a5c3],
    [0x0000002af31dc461, 0x1873bf3f70834acd, 0xae9f0f4f534f5d60],
    [0x000000044b82fa09, 0xb5a52cb98b405447, 0xc4a98187eebb22f0],
    [0x000000006df37f67, 0x5ef6eadf5ab9a207, 0x2d44268d97df837e],
    [0x000000000afebff0, 0xbcb24aafef78f69a, 0x51539d748f2ff38c],
    [0x0000000001197998, 0x12dea11197f27f0f, 0x6e885c8ba7eb31f4],
    [0x00000000001c25c2, 0x68497681c2650cb4, 0xbe40d60df7311e98],
    [0x000000000002d093, 0x70d42573603d4e12, 0x13067bce3251b642],
    [0x000000000000480e, 0xbe7b9d58566c87ce, 0x9b80a5fb05082bd3],
    [0x0000000000000734, 0xaca5f6226f0ada61, 0x75f343cc4d4d9dfb],
    [0x00000000000000b8, 0x77aa3236a4b44909, 0xbefeb9fad487c2ff],
    [0x0000000000000012, 0x725dd1d243aba0e7, 0x5fe645cc4873f9e6],
];
/// `(pi / 2)^(2k) / (2k)! * 2^126`, rounded, for `k` in `0..=7`: the first
/// coefficients of `cos(pi g / 2)` in `g^2`, with alternating signs.
pub(crate) const COS_HEAD: [U128; 8] = [
    w(0x4000000000000000, 0x0000000000000000),
    w(0x4ef4f326f9177969, 0x2b71366cc0460d64),
    w(0x103c1f081b5ac3b3, 0x53301e00faeda254),
    w(0x0155d3c7e3cbff9f, 0xc54fadbed913b5b1),
    w(0x000f0fa83448dd5d, 0x7a32742da8fda4bf),
    w(0x000069b47ca8812a, 0x2ea69edcdd89209f),
    w(0x000001f9d38a3763, 0xcc28dd7acdd0a50f),
    w(0x00000006db893d12, 0xc4a3cb6f0f050612),
];
/// The same for `k` in `8..=14`, times `2^96`.
pub(crate) const COS_TAIL: [u64; 7] = [
    0x48318b0bcb5fd2a6,
    0x0095062c8d7c18a2,
    0x0000f7b71846b68e,
    0x00000152ae4120fe,
    0x00000001838d8f43,
    0x0000000001789d66,
    0x0000000000013aac,
];
/// `(pi / 2)^(2k + 1) / (2k + 1)! * 2^126`, rounded, for `k` in `0..=7`:
/// the first coefficients of `sin(pi g / 2) / g` in `g^2`, with alternating
/// signs.
pub(crate) const SIN_HEAD: [U128; 8] = [
    w(0x6487ed5110b4611a, 0x62633145c06e0e69),
    w(0x295779cc4b7ca57d, 0x5771cbdc4abc920a),
    w(0x0519af19dd6ab874, 0x91f9a112781e8c31),
    w(0x004cb4b3398af616, 0xf997b85fd9197059),
    w(0x0002a0f0690fdcf0, 0x3720f58c8bbd5b1f),
    w(0x00000f183a7ef443, 0x8fb11de40761466b),
    w(0x0000003d1e869a03, 0x1ac6651a0ac95c4a),
    w(0x00000000b7d6dcf8, 0xaaba1c8a8d075e96),
];
/// The same for `k` in `8..=13`, times `2^100`.
pub(crate) const SIN_TAIL: [u64; 6] = [
    0x6abb0cabe4cd64a8,
    0x00c5202108fcaa38,
    0x00012877020d52cf,
    0x0000017215f879e2,
    0x00000001859c594c,
    0x00000000015e91ab,
];
/// The tail of the cosine is in units of 2^-96 and that of the sine in
/// units of 2^-100: the shifts that bring them to 2^-126.
pub(crate) const COS_SHIFT: u32 = 30;
pub(crate) const SIN_SHIFT: u32 = 26;

/// The weight of the allowance: the result is known to 2^-108 of one, that
/// is `scale >> ERR_SHIFT` units of 2^-62 of a step.
const ERR_SHIFT: u32 = 46;

/// `a * c / 2^192` split into its nearest integer `q` and the
/// rest `g`, with `|g| <= 1/2`: the integer, whether `g` is negative, and
/// `|g|` in units of 2^-128, rounded down. `c` has its most significant
/// limb first.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "the high half of a product is at most 2^64 - 2, so the carry fits; a * c / 2^192 is below 2^64 - 1, so its integer part is at most 2^64 - 2"
)]
pub(crate) const fn reduce(a: u64, c: [u64; 3]) -> (u64, bool, U128) {
    let [c2, c1, c0] = c;
    // The product on four limbs, less the lowest: a * c1 and the high half
    // of a * c0 are below 2^128 together.
    let x = U128::mul(a, c1).add(w(0, U128::mul(a, c0).hi));
    let top = U128::mul(a, c2);
    let (hi, carry) = x.hi.overflowing_add(top.lo);
    let q = top.hi + carry as u64;
    let g = w(hi, x.lo);
    if g.hi >> 63 == 1 {
        (q + 1, true, ZERO.sub(g))
    } else {
        (q, false, g)
    }
}

/// `head[0] - z (head[1] - z (...))` in units of 2^-126, for `z` in units
/// of 2^-128: the eight coefficients of `head`, then those of `tail`,
/// which are `2^shift` times smaller. The coefficients must decrease.
/// The early return is unreachable: every index is in range.
#[expect(clippy::arithmetic_side_effects, reason = "n > 0 in the loop")]
pub(crate) const fn series(z: U128, head: &[U128; 8], tail: &[u64], shift: u32) -> U128 {
    // The terms of the tail are below 2^-49 together: their factor is
    // computed on 64 bits.
    let mut h = w(0, poly(tail, z.hi)).shl(shift);
    let mut n = head.len();
    while n > 0 {
        n -= 1;
        let Some(c) = at(head, n) else {
            return ZERO;
        };
        // The coefficients decrease and z is below one: the product is
        // below the previous coefficient, itself below this one.
        h = c.sub(z.mul_high(h));
    }
    h
}

/// `sin(pi g / 2)` or `cos(pi g / 2)` in units of 2^-126, for `g` in units
/// of 2^-128, at most 2^127: within 2^-110 of the true value, and at most
/// one.
pub(crate) const fn unit(g: U128, cosine: bool) -> U128 {
    let z = g.mul_high(g);
    if cosine {
        series(z, &COS_HEAD, &COS_TAIL, COS_SHIFT)
    } else {
        g.mul_high(series(z, &SIN_HEAD, &SIN_TAIL, SIN_SHIFT))
    }
}

/// A count of quarter turns: its nearest integer modulo 2^64, whether the
/// rest `g` is negative, and `|g| <= 1/2` in units of 2^-128.
type Quarters = (u64, bool, U128);

/// `sin` or `cos` of `quarters` quarter turns, for an angle whose sign is
/// `negative`: whether the result is negative, and its magnitude in units
/// of 2^-62 of a step as a lower end, a best value and an upper end.
/// `exact` is the raw value of an angle in radians, which its sine does
/// not exceed below a quarter turn. Precondition: `scale <= 2^62`.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "scale <= 2^62 by the precondition and the unit is at most 2^126: the product is at most 2^124, and the allowance at most 2^16 + 2"
)]
const fn quadrant(
    negative: bool,
    exact: Option<u64>,
    (q, g_negative, g): Quarters,
    scale: u64,
    cosine: bool,
) -> (bool, (U128, U128, U128)) {
    // cos(x) = sin(x + pi / 2). In quarter turns: sin, cos, -sin, -cos.
    let quarter = q.wrapping_add(cosine as u64);
    let use_cos = quarter & 1 == 1;
    // The sine is odd, in the reduced argument and in x.
    let negative = (quarter & 2 == 2) ^ (!use_cos && g_negative) ^ (!cosine && negative);
    let m = unit(g, use_cos);
    // The scale times the unit, less than one unit of the result short.
    let best = U128::mul(scale, m.hi).add(w(0, U128::mul(scale, m.lo).hi));
    let err = w(0, (scale >> ERR_SHIFT) + 2);
    // No result is above one, and the sine of an angle in radians below a
    // quarter turn is below the angle.
    let cap = match exact {
        Some(a) if q == 0 && !cosine => a,
        _ => scale,
    };
    let cap = w(cap >> 2, cap << 62);
    let high = best.add(err);
    (
        negative,
        (
            sat_sub(best, err),
            best,
            if cap.lt(high) { cap } else { high },
        ),
    )
}

/// `sin(x)` or `cos(x)` for a non-zero `x = raw / scale`, with `|x| = |raw|
/// * c / 2^192` quarter turns: whether it is negative, and the interval of
/// its magnitude as [`quadrant`] gives it. Precondition: `scale <= 2^62`.
pub(crate) const fn interval(
    raw: i64,
    c: [u64; 3],
    scale: u64,
    cosine: bool,
) -> (bool, (U128, U128, U128)) {
    let a = raw.unsigned_abs();
    quadrant(raw.is_negative(), Some(a), reduce(a, c), scale, cosine)
}

/// A magnitude in steps of the format, from its interval and its sign,
/// rounded per `mode`.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "0 <= r <= 2^62: its opposite fits"
)]
const fn rounded(negative: bool, (low, mid, high): (U128, U128, U128), mode: Rounding) -> i64 {
    // The magnitude, rounded the other way for a negative result.
    let mode = match (negative, mode) {
        (true, Rounding::Floor) => Rounding::Ceil,
        (true, Rounding::Ceil) => Rounding::Floor,
        (_, m) => m,
    };
    let wide = match mode {
        Rounding::Floor | Rounding::Trunc => low,
        Rounding::Ceil => high,
        // The tie rule is applied to the magnitude, so that the sine stays
        // odd in these modes. No true result is a tie.
        Rounding::NearestTiesAway | Rounding::NearestTiesEven | Rounding::NearestTiesUp => mid,
    };
    // At most the scale: the upper end is capped, and the best value is
    // within the allowance of it.
    let r = wide.shr_round(62, mode).lo.cast_signed();
    if negative { -r } else { r }
}

/// `sin(x)` or `cos(x)` in steps of the format, with the arguments of
/// [`interval`].
const fn sin_cos(raw: i64, c: [u64; 3], scale: u64, cosine: bool, mode: Rounding) -> i64 {
    if raw == 0 {
        // The scale is at most 2^62 or 10^18.
        return if cosine { scale.cast_signed() } else { 0 };
    }
    let (negative, interval) = interval(raw, c, scale, cosine);
    rounded(negative, interval, mode)
}

/// `sin(x)` and `cos(x)` in steps of the format, from one reduction of the
/// argument: the two values of [`sin_cos`].
const fn pair(raw: i64, c: [u64; 3], scale: u64, mode: Rounding) -> (i64, i64) {
    if raw == 0 {
        return (0, scale.cast_signed());
    }
    let a = raw.unsigned_abs();
    let quarters = reduce(a, c);
    let (sin_negative, sin) = quadrant(raw.is_negative(), Some(a), quarters, scale, false);
    let (cos_negative, cos) = quadrant(raw.is_negative(), Some(a), quarters, scale, true);
    (
        rounded(sin_negative, sin, mode),
        rounded(cos_negative, cos, mode),
    )
}

/// `sin` or `cos` of an angle in turns, given in quarter turns, in steps
/// of the format. A whole number of quarter turns gives 0, the scale or
/// its opposite, exactly.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "the scale is at most 2^62 or 10^18, so it has an opposite"
)]
const fn of_turns(
    negative: bool,
    quarters: Quarters,
    scale: u64,
    cosine: bool,
    mode: Rounding,
) -> i64 {
    let (q, _, g) = quarters;
    if g.is_zero() {
        // sin, cos, -sin, -cos of zero; the sine is odd in the angle.
        let one = scale.cast_signed();
        let value = match q.wrapping_add(cosine as u64) & 3 {
            1 => one,
            3 => -one,
            _ => 0,
        };
        return if negative && !cosine { -value } else { value };
    }
    let (negative, interval) = quadrant(negative, None, quarters, scale, cosine);
    rounded(negative, interval, mode)
}

/// The quarter turns of `a / 2^f` turns, exactly: `a * 2^(2 - f)` split
/// into its nearest integer, modulo 2^64, and the rest.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "f is the F of an Fx64, at most 62"
)]
pub(crate) const fn fx_quarters(a: u64, f: u32) -> Quarters {
    // a * 2^(2 - f) on 64 integer bits and 128 fraction bits: the two
    // shifts drop what is above.
    let q = w(0, a).shl(66 - f).hi;
    let g = w(0, a).shl(130 - f);
    if g.hi >> 63 == 1 {
        (q.wrapping_add(1), true, ZERO.sub(g))
    } else {
        (q, false, g)
    }
}

/// The quarter turns of `a / scale` turns for a decimal scale whose
/// inverse is `inv`, up to a multiple of four: the rest is exact when it
/// is zero, and otherwise below the true one by less than 2^-127 (one
/// unit of the truncation, and 2^-130 from the inverse).
#[expect(
    clippy::arithmetic_side_effects,
    reason = "r < scale <= 10^18: 4 r is below 2^62 and each subtraction is guarded by its comparison; k <= 3 and reduce returns 0 or 1 for a product below one"
)]
pub(crate) const fn dec_quarters(a: u64, scale: u64, inv: [u64; 3]) -> Quarters {
    // A whole number of turns changes nothing: keep the fraction of a
    // turn, r / scale, and count its quarters. The early return is
    // unreachable: no scale is zero.
    let Some(r) = a.checked_rem(scale) else {
        return (0, false, ZERO);
    };
    let (mut r, mut k) = (4 * r, 0);
    if r >= 2 * scale {
        r -= 2 * scale;
        k += 2;
    }
    if r >= scale {
        r -= scale;
        k += 1;
    }
    if r == 0 {
        return (k, false, ZERO);
    }
    // r / scale = r * inv / 2^192, below one.
    let (up, g_negative, g) = reduce(r, inv);
    (k + up, g_negative, g)
}

/// `2 / (pi * 2^f) * 2^192`, rounded down: the constant of `Fx64<f>`.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "f is the F of an Fx64, at most 62; the two parts of each limb have no bit in common"
)]
const fn fx_constant(f: u32) -> [u64; 3] {
    let [c3, c2, c1, _] = TWO_OVER_PI;
    // The complement of the shift is taken in two steps, so that a shift
    // of zero stays in range.
    let up = 63 - f;
    [
        c3 >> f,
        ((c3 << 1) << up) + (c2 >> f),
        ((c2 << 1) << up) + (c1 >> f),
    ]
}

/// `sin(x)` or `cos(x)` for `x = raw / 2^f`, as a raw value of the same
/// format. `f` is the F of an Fx64, at most 62.
pub(crate) const fn fx_sin_cos(raw: i64, f: u32, cosine: bool, mode: Rounding) -> i64 {
    sin_cos(raw, fx_constant(f), 1 << f, cosine, mode)
}

/// `sin(x)` or `cos(x)` for `x = raw / 10^d`.
pub(crate) const fn dec_sin_cos(raw: i64, d: u32, cosine: bool, mode: Rounding) -> i64 {
    match (at(&TWO_OVER_PI_POW10, d as usize), 10u64.checked_pow(d)) {
        (Some(c), Some(scale)) => sin_cos(raw, c, scale, cosine, mode),
        _ => 0,
    }
}

/// `sin(x)` and `cos(x)` for `x = raw / 2^f`, from one reduction.
pub(crate) const fn fx_sin_cos_pair(raw: i64, f: u32, mode: Rounding) -> (i64, i64) {
    pair(raw, fx_constant(f), 1 << f, mode)
}

/// `sin(x)` and `cos(x)` for `x = raw / 10^d`, from one reduction.
pub(crate) const fn dec_sin_cos_pair(raw: i64, d: u32, mode: Rounding) -> (i64, i64) {
    match (at(&TWO_OVER_PI_POW10, d as usize), 10u64.checked_pow(d)) {
        (Some(c), Some(scale)) => pair(raw, c, scale, mode),
        _ => (0, 0),
    }
}

/// `sin` or `cos` of `raw / 2^f` turns, as a raw value of the same format.
/// `f` is the F of an Fx64, at most 62.
pub(crate) const fn fx_sin_cos_turns(raw: i64, f: u32, cosine: bool, mode: Rounding) -> i64 {
    let quarters = fx_quarters(raw.unsigned_abs(), f);
    of_turns(raw.is_negative(), quarters, 1 << f, cosine, mode)
}

/// `sin` and `cos` of `raw / 2^f` turns, from one reduction.
pub(crate) const fn fx_sin_cos_turns_pair(raw: i64, f: u32, mode: Rounding) -> (i64, i64) {
    let quarters = fx_quarters(raw.unsigned_abs(), f);
    (
        of_turns(raw.is_negative(), quarters, 1 << f, false, mode),
        of_turns(raw.is_negative(), quarters, 1 << f, true, mode),
    )
}

/// `sin` or `cos` of `raw / 10^d` turns.
pub(crate) const fn dec_sin_cos_turns(raw: i64, d: u32, cosine: bool, mode: Rounding) -> i64 {
    match (at(&INV_POW10, d as usize), 10u64.checked_pow(d)) {
        (Some(inv), Some(scale)) => {
            let quarters = dec_quarters(raw.unsigned_abs(), scale, inv);
            of_turns(raw.is_negative(), quarters, scale, cosine, mode)
        }
        _ => 0,
    }
}

/// `sin` and `cos` of `raw / 10^d` turns, from one reduction.
pub(crate) const fn dec_sin_cos_turns_pair(raw: i64, d: u32, mode: Rounding) -> (i64, i64) {
    match (at(&INV_POW10, d as usize), 10u64.checked_pow(d)) {
        (Some(inv), Some(scale)) => {
            let quarters = dec_quarters(raw.unsigned_abs(), scale, inv);
            (
                of_turns(raw.is_negative(), quarters, scale, false, mode),
                of_turns(raw.is_negative(), quarters, scale, true, mode),
            )
        }
        _ => (0, 0),
    }
}

#[cfg(test)]
#[allow(
    clippy::indexing_slicing,
    reason = "test code: an index out of range fails the test"
)]
mod tests {
    use super::*;
    use crate::big::{Big, FRAC, pi, recip_real, round_at, sin_cos_ref};
    use std::cmp::Ordering;

    const MODES: [Rounding; 6] = [
        Rounding::Floor,
        Rounding::Ceil,
        Rounding::Trunc,
        Rounding::NearestTiesAway,
        Rounding::NearestTiesEven,
        Rounding::NearestTiesUp,
    ];

    /// A big integer from its limbs, the most significant first.
    fn limbs(c: &[u64]) -> Big {
        c.iter()
            .fold(Big::zero(), |acc, &l| acc.shl(64).add(&Big::from_u64(l)))
    }

    fn big(v: U128) -> Big {
        limbs(&[v.hi, v.lo])
    }

    fn big3(c: [u64; 3]) -> Big {
        limbs(&c)
    }

    fn narrow(v: U128) -> u128 {
        (v.hi as u128) << 64 | v.lo as u128
    }

    /// Every constant is the documented value, recomputed by the reference.
    #[test]
    fn tables_are_the_documented_values() {
        let half_pi = pi().shr(1);
        let two_over_pi = recip_real(&half_pi);
        for d in 0..19u32 {
            let want = two_over_pi.div_u64(10u64.pow(d)).shr(FRAC - 192);
            assert!(
                big3(TWO_OVER_PI_POW10[d as usize]).cmp(&want) == Ordering::Equal,
                "{d}"
            );
        }
        // The binary constant is the first one shifted. The reference has
        // 256 fractional bits, which the table uses up: the two agree to
        // the last two of them.
        let top = limbs(&TWO_OVER_PI);
        assert!(top.abs_diff(&two_over_pi).cmp(&Big::from_u64(4)) == Ordering::Less);
        for f in 0..=62 {
            let want = top.shr(64 + f);
            assert!(big3(fx_constant(f)).cmp(&want) == Ordering::Equal, "{f}");
        }
        assert_eq!(fx_constant(0), TWO_OVER_PI_POW10[0]);
        // (pi / 2)^n / n!, for n from 0.
        let mut term = Big::real(1);
        for n in 0..=29u64 {
            if n > 0 {
                term = term.mul_real(&half_pi).div_u64(n);
            }
            let k = (n / 2) as usize;
            match (n % 2 == 0, k < 8) {
                (true, true) => assert_eq!(narrow(COS_HEAD[k]), round_at(&term, 126), "cos {k}"),
                (true, false) => {
                    assert_eq!(COS_TAIL[k - 8] as u128, round_at(&term, 96), "cos {k}")
                }
                (false, true) => assert_eq!(narrow(SIN_HEAD[k]), round_at(&term, 126), "sin {k}"),
                (false, false) if k < 14 => {
                    assert_eq!(SIN_TAIL[k - 8] as u128, round_at(&term, 100), "sin {k}")
                }
                _ => {}
            }
        }
        assert_eq!((COS_TAIL.len(), SIN_TAIL.len()), (7, 6));
        // The shifts are the gaps between the units.
        assert_eq!((126 - COS_SHIFT, 126 - SIN_SHIFT), (96, 100));
    }

    #[test]
    fn reduction_splits_the_product() {
        let half = [1 << 63, 0, 0];
        // a / 2 quarter turns.
        assert_eq!(reduce(0, half), (0, false, ZERO));
        assert_eq!(reduce(4, half), (2, false, ZERO));
        // A tie goes up, with a negative rest.
        assert_eq!(reduce(1, half), (1, true, w(1 << 63, 0)));
        assert_eq!(reduce(7, half), (4, true, w(1 << 63, 0)));
        // a / 2^65 and a * 3 / 8 quarter turns.
        assert_eq!(reduce(6, [0, 1 << 63, 0]), (0, false, w(3, 0)));
        assert_eq!(reduce(6, [0, 0, 1 << 63]), (0, false, w(0, 3)));
        let c = [3 << 61, 0, 0];
        assert_eq!(reduce(1, c), (0, false, w(3 << 61, 0)));
        assert_eq!(reduce(2, c), (1, true, w(1 << 62, 0)));
        assert_eq!(reduce(3, c), (1, false, w(1 << 61, 0)));
        // The largest product is below 2^64 - 1: its nearest integer fits.
        assert_eq!(reduce(u64::MAX, [u64::MAX; 3]), (u64::MAX, true, w(0, 1)));
        // Against the product on big integers, carries included.
        let mut x = 0x9e37_79b9_7f4a_7c15u64;
        let mut next = || {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            x
        };
        let mut cases = std::vec![
            (u64::MAX, [u64::MAX; 3]),
            (u64::MAX, [1 << 63, 0, 0]),
            (u64::MAX, [u64::MAX, 0, u64::MAX]),
            (u64::MAX, [0, u64::MAX, u64::MAX]),
            (1 << 63, fx_constant(0)),
            (3, [u64::MAX; 3]),
        ];
        for _ in 0..2_000 {
            cases.push((
                next() >> (next() % 64),
                [next() >> (next() % 64), next(), next()],
            ));
        }
        for (a, c) in cases {
            let t = big3(c).mul_u64(a);
            let floor = t.shr(192).low_u128() as u64;
            let rest = t.shr(64).low_u128();
            let want = if rest >> 127 == 1 {
                (floor.wrapping_add(1), true, rest.wrapping_neg())
            } else {
                (floor, false, rest)
            };
            let (q, negative, g) = reduce(a, c);
            assert_eq!((q, negative, narrow(g)), want, "{a} {c:?}");
        }
    }

    #[test]
    fn series_alternates() {
        // The coefficients 2^(120 - 4k) in units of 2^-126, and a tail of
        // one unit of 2^-96, that is 2^30 units. At z = 1/4 the term k is
        // 2^(120 - 6k), and the tail, at the power 8, is 2^14.
        let mut head = [ZERO; 8];
        let mut want = 1u128 << 14;
        for (k, c) in head.iter_mut().enumerate() {
            *c = w(1 << (56 - 4 * k), 0);
            let term = 1u128 << (120 - 6 * k);
            want = if k % 2 == 0 { want + term } else { want - term };
        }
        let quarter = w(1 << 62, 0);
        assert_eq!(narrow(series(quarter, &head, &[1], 30)), want);
        // A shift four bits shorter: a tail sixteen times smaller.
        assert_eq!(
            narrow(series(quarter, &head, &[1], 26)),
            want - (1 << 14) + (1 << 10)
        );
        // No tail, and z = 0.
        assert_eq!(narrow(series(quarter, &head, &[], 30)), want - (1 << 14));
        assert_eq!(series(ZERO, &head, &[1], 30), w(1 << 56, 0));
        // z = 1/2: the term k is 2^(120 - 5k), and the tail 2^22.
        let mut want = 1u128 << 22;
        for k in 0..8 {
            let term = 1u128 << (120 - 5 * k);
            want = if k % 2 == 0 { want + term } else { want - term };
        }
        assert_eq!(narrow(series(w(1 << 63, 0), &head, &[1], 30)), want);
    }

    /// The format arguments of `interval`: Fx64<F> for `fx`, Dec64<D>
    /// otherwise.
    fn format(fx: bool, n: u32) -> ([u64; 3], u64) {
        if fx {
            (fx_constant(n), 1 << n)
        } else {
            (TWO_OVER_PI_POW10[n as usize], 10u64.pow(n))
        }
    }

    /// The error of the kernel against the reference, in units of 2^-126
    /// (the error relative to one); the true result must lie in the
    /// interval, which is no wider than the allowance on each side.
    fn kernel_error(fx: bool, n: u32, raw: i64, cosine: bool) -> u128 {
        let (c, scale) = format(fx, n);
        let (negative, (low, mid, high)) = interval(raw, c, scale, cosine);
        let (want_negative, y) = sin_cos_ref(raw, scale, scale, cosine);
        let what = std::format!("{fx} {n} {raw} {cosine}");
        assert_eq!(negative, want_negative, "{what}");
        let at = |v: U128| big(v).shl(FRAC - 62);
        assert!(at(low).cmp(&y) != Ordering::Greater, "low {what}");
        assert!(at(high).cmp(&y) != Ordering::Less, "high {what}");
        assert!(!mid.lt(low) && !high.lt(low), "order {what}");
        let width = high.sub(low);
        assert!(
            width.hi == 0 && width.lo <= 2 * ((scale >> ERR_SHIFT) + 2),
            "width {what}"
        );
        // The kernel itself, before the product by the scale.
        let (q, _, g) = reduce(raw.unsigned_abs(), c);
        let m = unit(g, (q + cosine as u64) % 2 == 1);
        let (_, y) = sin_cos_ref(raw, scale, 1, cosine);
        big(m)
            .shl(FRAC - 126)
            .abs_diff(&y)
            .shr(FRAC - 126)
            .low_u128()
    }

    /// The raw value closest to a multiple of pi / 2 in each format (from
    /// the continued fraction of 2 / (pi * scale)): `(fx, n, raw)`.
    const CLOSEST: [(bool, u32, i64); 82] = [
        (true, 0, 2_646_693_125_139_304_345),
        (true, 1, 2_646_693_125_139_304_345),
        (true, 2, 5_293_386_250_278_608_690),
        (true, 3, 430_010_946_591_069_243),
        (true, 4, 860_021_893_182_138_486),
        (true, 5, 1_720_043_786_364_276_972),
        (true, 6, 8_436_717_767_601_871_165),
        (true, 7, 4_996_630_194_873_317_221),
        (true, 8, 1_883_544_950_583_790_667),
        (true, 9, 1_883_544_950_583_790_667),
        (true, 10, 3_767_089_901_167_581_334),
        (true, 11, 7_534_179_802_335_162_668),
        (true, 12, 3_034_616_224_239_152_881),
        (true, 13, 6_069_232_448_478_305_762),
        (true, 14, 5_964_510_931_952_866_693),
        (true, 15, 6_173_953_965_003_744_831),
        (true, 16, 6_173_953_965_003_744_831),
        (true, 17, 5_336_181_832_800_232_279),
        (true, 18, 5_336_181_832_800_232_279),
        (true, 19, 8_687_270_361_614_282_487),
        (true, 20, 1_985_093_303_986_182_071),
        (true, 21, 3_970_186_607_972_364_142),
        (true, 22, 7_940_373_215_944_728_284),
        (true, 23, 491_299_012_647_073_665),
        (true, 24, 491_299_012_647_073_665),
        (true, 25, 982_598_025_294_147_330),
        (true, 26, 1_965_196_050_588_294_660),
        (true, 27, 3_930_392_101_176_589_320),
        (true, 28, 7_860_784_202_353_178_640),
        (true, 29, 2_774_851_117_601_566_901),
        (true, 30, 2_774_851_117_601_566_901),
        (true, 31, 2_774_851_117_601_566_901),
        (true, 32, 2_774_851_117_601_566_901),
        (true, 33, 5_549_702_235_203_133_802),
        (true, 34, 6_453_949_180_783_481_497),
        (true, 35, 4_645_455_289_622_786_107),
        (true, 36, 8_262_443_071_944_176_887),
        (true, 37, 8_262_443_071_944_176_887),
        (true, 38, 6_205_508_057_341_386_233),
        (true, 39, 6_205_508_057_341_386_233),
        (true, 40, 2_022_232_001_069_776_383),
        (true, 41, 4_044_464_002_139_552_766),
        (true, 42, 6_344_320_111_473_443_317),
        (true, 43, 6_344_320_111_473_443_317),
        (true, 44, 6_344_320_111_473_443_317),
        (true, 45, 6_344_320_111_473_443_317),
        (true, 46, 7_612_543_030_971_854_403),
        (true, 47, 7_612_543_030_971_854_403),
        (true, 48, 2_539_651_352_978_210_059),
        (true, 49, 2_539_651_352_978_210_059),
        (true, 50, 2_539_651_352_978_210_059),
        (true, 51, 2_539_651_352_978_210_059),
        (true, 52, 2_539_651_352_978_210_059),
        (true, 53, 5_079_302_705_956_420_118),
        (true, 54, 7_413_801_164_125_805_409),
        (true, 55, 7_413_801_164_125_805_409),
        (true, 56, 1_924_192_668_551_735_755),
        (true, 57, 3_848_385_337_103_471_510),
        (true, 58, 9_055_024_322_596_403_553),
        (true, 59, 9_055_024_322_596_403_553),
        (true, 60, 9_055_024_322_596_403_553),
        (true, 61, 3_622_009_729_038_561_421),
        (true, 62, 7_244_019_458_077_122_842),
        (false, 0, 2_646_693_125_139_304_345),
        (false, 1, 430_010_946_591_069_243),
        (false, 2, 2_150_054_732_955_346_215),
        (false, 3, 902_537_965_266_708_497),
        (false, 4, 4_512_689_826_333_542_485),
        (false, 5, 5_735_955_465_295_334_538),
        (false, 6, 1_901_863_647_568_128_635),
        (false, 7, 3_484_083_610_804_528_809),
        (false, 8, 6_680_520_454_121_813_419),
        (false, 9, 8_118_754_291_558_034_414),
        (false, 10, 4_637_925_521_884_647_195),
        (false, 11, 449_484_782_629_053_783),
        (false, 12, 4_494_847_826_290_537_830),
        (false, 13, 981_292_173_312_039_867),
        (false, 14, 5_497_001_745_618_740_719),
        (false, 15, 408_407_044_966_673_121),
        (false, 16, 408_407_044_966_673_121),
        (false, 17, 2_042_035_224_833_365_605),
        (false, 18, 6_283_185_307_179_586_477),
    ];

    /// The closest approach of a raw value to a non-zero multiple of
    /// pi / 2, as the book states it: 2^-67.9 quarter turn, in Fx64<52>.
    #[test]
    fn closest_approach_is_the_documented_one() {
        let mut least = u128::MAX;
        for (fx, n, raw) in CLOSEST {
            let (q, _, g) = reduce(raw as u64, format(fx, n).0);
            assert!(q > 0, "{fx} {n}");
            // In units of 2^-128: far above the 2 units of the reduction.
            let g = narrow(g);
            assert!(g >> 59 != 0 && g >> 66 == 0, "{fx} {n} {g}");
            if g < least {
                least = g;
                assert!(fx && n <= 52, "{fx} {n}");
            }
        }
        // 2^-67.87 = 1.094 * 2^-68.
        assert_eq!(least >> 52, 0x119);
    }

    #[test]
    fn kernel_contains_the_true_value() {
        let mut worst = 0;
        let mut check = |fx: bool, n: u32, raw: i64| {
            for cosine in [false, true] {
                worst = worst.max(kernel_error(fx, n, raw, cosine));
            }
        };
        for (fx, n, raw) in CLOSEST {
            for r in [raw - 1, raw, -raw] {
                check(fx, n, r);
            }
            check(fx, n, raw.saturating_add(1));
        }
        let mut x = 0x2545_f491_4f6c_dd1du64;
        for fx in [true, false] {
            for n in 0..if fx { 63 } else { 19 } {
                let one = format(fx, n).1 as i128;
                let mut raws = std::vec![
                    1,
                    2,
                    3,
                    one,
                    one / 2,
                    one * 3 / 2 + 1,
                    one * 11 / 14,
                    one * 11 / 7
                ];
                raws.extend([
                    one * 22 / 7,
                    one * 355 / 113,
                    i64::MAX as i128,
                    i64::MIN as i128,
                ]);
                for _ in 0..40 {
                    x ^= x << 13;
                    x ^= x >> 7;
                    x ^= x << 17;
                    raws.push(x as i64 as i128);
                    raws.push((x >> 2) as i128 % (8 * one + 1));
                }
                for raw in raws {
                    if raw != 0 && raw >= i64::MIN as i128 && raw <= i64::MAX as i128 {
                        check(fx, n, raw as i64);
                        check(fx, n, (-raw).max(i64::MIN as i128) as i64);
                    }
                }
            }
        }
        // Derived in docs/math/wide-trig.md: below 2^-110 of one, that is
        // 2^16 units of 2^-126.
        assert!(worst < 1 << 16, "{worst}");
        // Recorded in the book: 2^14.3 units.
        assert!(worst > 19_000 && worst < 20_500, "{worst}");
    }

    #[test]
    fn zero_is_exact() {
        for mode in MODES {
            for f in 0..=62 {
                assert_eq!(fx_sin_cos(0, f, false, mode), 0);
                assert_eq!(fx_sin_cos(0, f, true, mode), 1 << f);
            }
            for d in 0..=18 {
                assert_eq!(dec_sin_cos(0, d, false, mode), 0);
                assert_eq!(dec_sin_cos(0, d, true, mode), 10i64.pow(d));
            }
            // Outside the formats.
            assert_eq!(dec_sin_cos(1, 19, false, mode), 0);
            assert_eq!(dec_sin_cos(1, 19, true, mode), 0);
        }
    }

    /// `sin` or `cos` in Fx64<n> for `fx`, in Dec64<n> otherwise.
    fn steps(fx: bool, n: u32, raw: i64, cosine: bool, mode: Rounding) -> i64 {
        if fx {
            fx_sin_cos(raw, n, cosine, mode)
        } else {
            dec_sin_cos(raw, n, cosine, mode)
        }
    }

    /// One column per mode: Floor, Ceil, Trunc, Away, Even, Up. The
    /// expected values are from an independent computation with 760 bits.
    #[test]
    fn rounds_once_in_every_mode() {
        type Rows<'a> = &'a [(i64, bool, [i64; 6])];
        // Fx64<32>: sin(1) is 3614090360.28 steps, cos(1) 2320580733.66,
        // cos(2) -1787337053.30, sin(4) -3250441966.88, cos(4)
        // -2807377974.85, sin(5.5) -3030272624.33; then both ends of the
        // range, 2^31 radians.
        let fx32: Rows = &[
            (
                4_294_967_296,
                false,
                [
                    3_614_090_360,
                    3_614_090_361,
                    3_614_090_360,
                    3_614_090_360,
                    3_614_090_360,
                    3_614_090_360,
                ],
            ),
            (
                -4_294_967_296,
                false,
                [
                    -3_614_090_361,
                    -3_614_090_360,
                    -3_614_090_360,
                    -3_614_090_360,
                    -3_614_090_360,
                    -3_614_090_360,
                ],
            ),
            (
                4_294_967_296,
                true,
                [
                    2_320_580_733,
                    2_320_580_734,
                    2_320_580_733,
                    2_320_580_734,
                    2_320_580_734,
                    2_320_580_734,
                ],
            ),
            (
                -4_294_967_296,
                true,
                [
                    2_320_580_733,
                    2_320_580_734,
                    2_320_580_733,
                    2_320_580_734,
                    2_320_580_734,
                    2_320_580_734,
                ],
            ),
            (
                8_589_934_592,
                true,
                [
                    -1_787_337_054,
                    -1_787_337_053,
                    -1_787_337_053,
                    -1_787_337_053,
                    -1_787_337_053,
                    -1_787_337_053,
                ],
            ),
            (
                17_179_869_184,
                false,
                [
                    -3_250_441_967,
                    -3_250_441_966,
                    -3_250_441_966,
                    -3_250_441_967,
                    -3_250_441_967,
                    -3_250_441_967,
                ],
            ),
            (
                -17_179_869_184,
                false,
                [
                    3_250_441_966,
                    3_250_441_967,
                    3_250_441_966,
                    3_250_441_967,
                    3_250_441_967,
                    3_250_441_967,
                ],
            ),
            (
                17_179_869_184,
                true,
                [
                    -2_807_377_975,
                    -2_807_377_974,
                    -2_807_377_974,
                    -2_807_377_975,
                    -2_807_377_975,
                    -2_807_377_975,
                ],
            ),
            (
                23_622_320_128,
                false,
                [
                    -3_030_272_625,
                    -3_030_272_624,
                    -3_030_272_624,
                    -3_030_272_624,
                    -3_030_272_624,
                    -3_030_272_624,
                ],
            ),
            (
                9_223_372_036_854_775_807,
                false,
                [
                    -4_171_745_440,
                    -4_171_745_439,
                    -4_171_745_439,
                    -4_171_745_440,
                    -4_171_745_440,
                    -4_171_745_440,
                ],
            ),
            (
                9_223_372_036_854_775_807,
                true,
                [
                    1_021_412_777,
                    1_021_412_778,
                    1_021_412_777,
                    1_021_412_777,
                    1_021_412_777,
                    1_021_412_777,
                ],
            ),
            (
                -9_223_372_036_854_775_808,
                false,
                [
                    4_171_745_439,
                    4_171_745_440,
                    4_171_745_439,
                    4_171_745_439,
                    4_171_745_439,
                    4_171_745_439,
                ],
            ),
            (
                -9_223_372_036_854_775_808,
                true,
                [
                    1_021_412_778,
                    1_021_412_779,
                    1_021_412_778,
                    1_021_412_778,
                    1_021_412_778,
                    1_021_412_778,
                ],
            ),
        ];
        // Dec64<12>: 0.5, 3 and 100 radians, and the end of the range.
        let dec12: Rows = &[
            (
                500_000_000_000,
                false,
                [
                    479_425_538_604,
                    479_425_538_605,
                    479_425_538_604,
                    479_425_538_604,
                    479_425_538_604,
                    479_425_538_604,
                ],
            ),
            (
                500_000_000_000,
                true,
                [
                    877_582_561_890,
                    877_582_561_891,
                    877_582_561_890,
                    877_582_561_890,
                    877_582_561_890,
                    877_582_561_890,
                ],
            ),
            (
                3_000_000_000_000,
                false,
                [
                    141_120_008_059,
                    141_120_008_060,
                    141_120_008_059,
                    141_120_008_060,
                    141_120_008_060,
                    141_120_008_060,
                ],
            ),
            (
                3_000_000_000_000,
                true,
                [
                    -989_992_496_601,
                    -989_992_496_600,
                    -989_992_496_600,
                    -989_992_496_600,
                    -989_992_496_600,
                    -989_992_496_600,
                ],
            ),
            (
                100_000_000_000_000,
                false,
                [
                    -506_365_641_110,
                    -506_365_641_109,
                    -506_365_641_109,
                    -506_365_641_110,
                    -506_365_641_110,
                    -506_365_641_110,
                ],
            ),
            (
                100_000_000_000_000,
                true,
                [
                    862_318_872_287,
                    862_318_872_288,
                    862_318_872_287,
                    862_318_872_288,
                    862_318_872_288,
                    862_318_872_288,
                ],
            ),
            (
                9_223_372_036_854_775_807,
                false,
                [
                    999_946_845_090,
                    999_946_845_091,
                    999_946_845_090,
                    999_946_845_091,
                    999_946_845_091,
                    999_946_845_091,
                ],
            ),
            (
                9_223_372_036_854_775_807,
                true,
                [
                    -10_310_528_253,
                    -10_310_528_252,
                    -10_310_528_252,
                    -10_310_528_252,
                    -10_310_528_252,
                    -10_310_528_252,
                ],
            ),
        ];
        // The finest formats: one radian and both ends of the range.
        let fx62: Rows = &[
            (
                4_611_686_018_427_387_904,
                false,
                [
                    3_880_599_975_550_901_256,
                    3_880_599_975_550_901_257,
                    3_880_599_975_550_901_256,
                    3_880_599_975_550_901_256,
                    3_880_599_975_550_901_256,
                    3_880_599_975_550_901_256,
                ],
            ),
            (
                4_611_686_018_427_387_904,
                true,
                [
                    2_491_704_589_696_177_956,
                    2_491_704_589_696_177_957,
                    2_491_704_589_696_177_956,
                    2_491_704_589_696_177_956,
                    2_491_704_589_696_177_956,
                    2_491_704_589_696_177_956,
                ],
            ),
            (
                9_223_372_036_854_775_807,
                false,
                [
                    4_193_394_229_883_997_119,
                    4_193_394_229_883_997_120,
                    4_193_394_229_883_997_119,
                    4_193_394_229_883_997_120,
                    4_193_394_229_883_997_120,
                    4_193_394_229_883_997_120,
                ],
            ),
            (
                9_223_372_036_854_775_807,
                true,
                [
                    -1_919_138_547_717_244_068,
                    -1_919_138_547_717_244_067,
                    -1_919_138_547_717_244_067,
                    -1_919_138_547_717_244_067,
                    -1_919_138_547_717_244_067,
                    -1_919_138_547_717_244_067,
                ],
            ),
            (
                -9_223_372_036_854_775_808,
                false,
                [
                    -4_193_394_229_883_997_120,
                    -4_193_394_229_883_997_119,
                    -4_193_394_229_883_997_119,
                    -4_193_394_229_883_997_119,
                    -4_193_394_229_883_997_119,
                    -4_193_394_229_883_997_119,
                ],
            ),
            (
                -9_223_372_036_854_775_808,
                true,
                [
                    -1_919_138_547_717_244_069,
                    -1_919_138_547_717_244_068,
                    -1_919_138_547_717_244_068,
                    -1_919_138_547_717_244_068,
                    -1_919_138_547_717_244_068,
                    -1_919_138_547_717_244_068,
                ],
            ),
        ];
        let dec18: Rows = &[
            (
                1_000_000_000_000_000_000,
                false,
                [
                    841_470_984_807_896_506,
                    841_470_984_807_896_507,
                    841_470_984_807_896_506,
                    841_470_984_807_896_507,
                    841_470_984_807_896_507,
                    841_470_984_807_896_507,
                ],
            ),
            (
                1_000_000_000_000_000_000,
                true,
                [
                    540_302_305_868_139_717,
                    540_302_305_868_139_718,
                    540_302_305_868_139_717,
                    540_302_305_868_139_717,
                    540_302_305_868_139_717,
                    540_302_305_868_139_717,
                ],
            ),
            (
                9_223_372_036_854_775_807,
                false,
                [
                    200_047_033_033_763_361,
                    200_047_033_033_763_362,
                    200_047_033_033_763_361,
                    200_047_033_033_763_361,
                    200_047_033_033_763_361,
                    200_047_033_033_763_361,
                ],
            ),
            (
                9_223_372_036_854_775_807,
                true,
                [
                    -979_786_295_359_548_490,
                    -979_786_295_359_548_489,
                    -979_786_295_359_548_489,
                    -979_786_295_359_548_490,
                    -979_786_295_359_548_490,
                    -979_786_295_359_548_490,
                ],
            ),
            (
                -9_223_372_036_854_775_808,
                false,
                [
                    -200_047_033_033_763_361,
                    -200_047_033_033_763_360,
                    -200_047_033_033_763_360,
                    -200_047_033_033_763_360,
                    -200_047_033_033_763_360,
                    -200_047_033_033_763_360,
                ],
            ),
            (
                -9_223_372_036_854_775_808,
                true,
                [
                    -979_786_295_359_548_490,
                    -979_786_295_359_548_489,
                    -979_786_295_359_548_489,
                    -979_786_295_359_548_490,
                    -979_786_295_359_548_490,
                    -979_786_295_359_548_490,
                ],
            ),
        ];
        // Fx64<0>: the result is 0, 1 or -1.
        let fx0: Rows = &[
            (1, false, [0, 1, 0, 1, 1, 1]),
            (1, true, [0, 1, 0, 1, 1, 1]),
            (9_223_372_036_854_775_807, false, [0, 1, 0, 1, 1, 1]),
            (9_223_372_036_854_775_807, true, [0, 1, 0, 1, 1, 1]),
            (-9_223_372_036_854_775_808, false, [-1, 0, 0, -1, -1, -1]),
            (-9_223_372_036_854_775_808, true, [0, 1, 0, 0, 0, 0]),
        ];
        for (fx, n, rows) in [
            (true, 32, fx32),
            (false, 12, dec12),
            (true, 62, fx62),
            (false, 18, dec18),
            (true, 0, fx0),
        ] {
            for &(raw, cosine, want) in rows {
                for (mode, w) in MODES.into_iter().zip(want) {
                    assert_eq!(
                        steps(fx, n, raw, cosine, mode),
                        w,
                        "{fx} {n} {raw} {cosine} {mode:?}"
                    );
                }
            }
        }
    }

    /// Beside zero the results are the correctly rounded ones, in the
    /// finest formats too: sin(x) is just below x and cos(x) just below
    /// one, by less than the allowance on the result.
    #[test]
    fn beside_zero_the_results_are_correctly_rounded() {
        for (fx, n) in [
            (true, 62),
            (true, 61),
            (true, 32),
            (false, 18),
            (false, 17),
            (false, 9),
        ] {
            let one = format(fx, n).1 as i64;
            for raw in [1i64, 2, 3, 7, 100, 1_000, 30_000] {
                // x - x^3 / 6 is within a step of x while raw^3 < 6 S^2,
                // and 1 - x^2 / 2 within a step of one while raw^2 < 2 S:
                // true of all of these in these formats.
                assert!((raw as i128).pow(2) < 2 * one as i128);
                for (mode, w) in MODES
                    .into_iter()
                    .zip([raw - 1, raw, raw - 1, raw, raw, raw])
                {
                    assert_eq!(steps(fx, n, raw, false, mode), w, "{fx} {n} {raw}");
                    assert_eq!(steps(fx, n, -raw, false, mode), {
                        // The opposite, with Floor and Ceil exchanged.
                        match mode {
                            Rounding::Floor => -raw,
                            Rounding::Ceil => 1 - raw,
                            _ => -w,
                        }
                    });
                }
                for (mode, w) in MODES
                    .into_iter()
                    .zip([one - 1, one, one - 1, one, one, one])
                {
                    assert_eq!(steps(fx, n, raw, true, mode), w, "{fx} {n} {raw}");
                    assert_eq!(steps(fx, n, -raw, true, mode), w, "{fx} {n} -{raw}");
                }
            }
        }
    }

    /// Beside a quarter turn the sine is just below one, and no mode
    /// returns more than one: the raw values nearest to pi / 2 in the
    /// finest formats.
    #[test]
    fn beside_a_quarter_turn_the_sine_stays_below_one() {
        for (fx, n, raw) in [
            (true, 62, 7_244_019_458_077_122_842i64),
            (true, 61, 3_622_009_729_038_561_421),
            (false, 18, 1_570_796_326_794_896_619),
        ] {
            let one = format(fx, n).1 as i64;
            for (mode, w) in MODES
                .into_iter()
                .zip([one - 1, one, one - 1, one, one, one])
            {
                for r in [raw - 1, raw, raw + 1] {
                    assert_eq!(steps(fx, n, r, false, mode), w, "{fx} {n} {r} {mode:?}");
                    assert_eq!(steps(fx, n, -r, false, mode), {
                        match mode {
                            Rounding::Floor => -one,
                            Rounding::Ceil => 1 - one,
                            _ => -w,
                        }
                    });
                }
            }
            // And the cosine is beside zero, of either sign.
            for mode in MODES {
                assert!(steps(fx, n, raw, true, mode).abs() <= 1);
            }
            // Its sign is the true one: positive below pi / 2, negative
            // above, two steps away as half a step away.
            for mode in MODES {
                assert!(steps(fx, n, raw - 2, true, mode) >= 1, "{fx} {n} {mode:?}");
                assert!(steps(fx, n, raw + 2, true, mode) <= -1, "{fx} {n} {mode:?}");
            }
            assert!(steps(fx, n, raw - 1, true, Rounding::Floor) >= 0);
            assert!(steps(fx, n, raw - 1, true, Rounding::Ceil) >= 1);
            assert!(steps(fx, n, raw + 1, true, Rounding::Floor) <= -1);
            assert!(steps(fx, n, raw + 1, true, Rounding::Ceil) <= 0);
        }
    }

    /// The magnitude never exceeds one, in any mode, at the arguments
    /// nearest to the multiples of a quarter turn; and the result that is
    /// beside zero there has the sign of the true one.
    #[test]
    fn never_above_one() {
        for (fx, n, raw) in CLOSEST {
            let scale = format(fx, n).1;
            for r in [raw, -raw, raw - 1, raw.saturating_add(1)] {
                for cosine in [false, true] {
                    let (negative, _) = sin_cos_ref(r, scale, scale, cosine);
                    for mode in MODES {
                        let got = steps(fx, n, r, cosine, mode);
                        assert!(
                            got.unsigned_abs() <= scale,
                            "{fx} {n} {r} {cosine} {mode:?}"
                        );
                        assert!(
                            got == 0 || (got < 0) == negative,
                            "sign {fx} {n} {r} {cosine} {mode:?}"
                        );
                    }
                }
            }
        }
    }

    /// The arguments on which the 32-bit kernel steps outward
    /// (`docs/math/trig.md`) are not cases here: `Fx64<30>` returns the
    /// correctly rounded value.
    #[test]
    fn finer_than_the_32_bit_kernel() {
        // cos(791 898 973 / 2^30) is 794 722 457 steps and a hair.
        assert_eq!(
            fx_sin_cos(791_898_973, 30, true, Rounding::Floor),
            794_722_457
        );
        assert_eq!(
            fx_sin_cos(791_898_973, 30, true, Rounding::Ceil),
            794_722_458
        );
        // sin(880 035 395 / 2^30) is a hair below 784 766 459 steps.
        assert_eq!(
            fx_sin_cos(880_035_395, 30, false, Rounding::Ceil),
            784_766_459
        );
        assert_eq!(
            fx_sin_cos(880_035_395, 30, false, Rounding::Floor),
            784_766_458
        );
        // cos(2 030 272 424 / 2^30) is beside a half step.
        for mode in [
            Rounding::NearestTiesAway,
            Rounding::NearestTiesEven,
            Rounding::NearestTiesUp,
        ] {
            assert_eq!(fx_sin_cos(2_030_272_424, 30, true, mode), -337_806_299);
        }
    }

    /// The formats of the rows of [`turns_round_once_in_every_mode`].
    const FX_ROW: u32 = 32;
    const DEC_ROW: u32 = 12;

    /// `floor(2^192 / 10^d)`, recomputed.
    #[test]
    fn inverse_powers_of_ten() {
        assert_eq!(INV_POW10[0], [u64::MAX; 3]);
        for d in 1..19u32 {
            let want = Big::from_u64(1).shl(192).div_u64(10u64.pow(d));
            assert_eq!(big3(INV_POW10[d as usize]), want, "{d}");
        }
    }

    #[test]
    fn binary_turns_reduce_exactly() {
        assert_eq!(fx_quarters(0, 7), (0, false, ZERO));
        assert_eq!(fx_quarters(1, 2), (1, false, ZERO));
        assert_eq!(fx_quarters(3, 0), (12, false, ZERO));
        assert_eq!(fx_quarters(3, 1), (6, false, ZERO));
        // An eighth of a turn is half a quarter: the tie goes up.
        assert_eq!(fx_quarters(1, 3), (1, true, w(1 << 63, 0)));
        assert_eq!(fx_quarters(1, 4), (0, false, w(1 << 62, 0)));
        assert_eq!(fx_quarters(7, 4), (2, true, w(1 << 62, 0)));
        assert_eq!(fx_quarters(1, 62), (0, false, w(0, 1 << 4).shl(64)));
        assert_eq!(fx_quarters(1, 62).2, w(16, 0));
        // The count is kept modulo 2^64: a multiple of four is dropped.
        assert_eq!(fx_quarters(u64::MAX, 0), (u64::MAX - 3, false, ZERO));
        assert_eq!(fx_quarters(u64::MAX, 62), (16, true, w(16, 0)));
        // Against the shift on big integers: a * 2^(2 - f), in 2^-128.
        let mut x = 0x2545_f491_4f6c_dd1du64;
        for f in 0..=62u32 {
            for _ in 0..200 {
                x ^= x << 13;
                x ^= x >> 7;
                x ^= x << 17;
                let a = x >> ((x >> 58) % 64);
                let t = Big::from_u64(a).shl(130 - f);
                let floor = t.shr(128).low_u128() as u64;
                let rest = t.low_u128();
                let want = if rest >> 127 == 1 {
                    (floor.wrapping_add(1), true, rest.wrapping_neg())
                } else {
                    (floor, false, rest)
                };
                let (q, negative, g) = fx_quarters(a, f);
                assert_eq!((q, negative, narrow(g)), want, "{a} {f}");
            }
        }
    }

    /// The decimal reduction drops the whole turns, is exact at a whole
    /// number of quarter turns, and elsewhere is below the true count by
    /// less than 2^-127, never zero.
    #[test]
    fn decimal_turns_reduce_within_the_bound() {
        assert_eq!(dec_quarters(0, 100, INV_POW10[2]), (0, false, ZERO));
        assert_eq!(dec_quarters(25, 100, INV_POW10[2]), (1, false, ZERO));
        assert_eq!(dec_quarters(50, 100, INV_POW10[2]), (2, false, ZERO));
        assert_eq!(dec_quarters(75, 100, INV_POW10[2]), (3, false, ZERO));
        assert_eq!(dec_quarters(975, 100, INV_POW10[2]), (3, false, ZERO));
        assert_eq!(dec_quarters(7, 1, INV_POW10[0]), (0, false, ZERO));
        assert_eq!(dec_quarters(15, 10, INV_POW10[1]), (2, false, ZERO));
        let mut x = 0x9e37_79b9_7f4a_7c15u64;
        for d in 0..19u32 {
            let scale = 10u64.pow(d);
            let mut cases = std::vec![1, 2, scale / 8, scale / 8 + 1, scale - 1, u64::MAX];
            for k in 0..=16 {
                let part = (k * scale as u128 / 16) as u64;
                cases.extend([part, part + 1]);
            }
            for _ in 0..200 {
                x ^= x << 13;
                x ^= x >> 7;
                x ^= x << 17;
                cases.push(x >> ((x >> 58) % 64));
            }
            for a in cases {
                let (k, negative, g) = dec_quarters(a, scale, INV_POW10[d as usize]);
                let r = 4 * (a % scale);
                if r.is_multiple_of(scale) {
                    assert_eq!((k, negative, g), (r / scale, false, ZERO), "{a} {d}");
                    continue;
                }
                assert!(!g.is_zero() && narrow(g) <= 1 << 127, "{a} {d}");
                let rest = big(g).shl(FRAC - 128);
                let got = if negative {
                    Big::real(k).sub(&rest)
                } else {
                    Big::real(k).add(&rest)
                };
                // The reference quotient is itself 2^-256 short at most.
                let want = Big::real(r).div_u64(scale);
                let short = want.add(&Big::from_u64(1)).sub(&got);
                assert!(
                    short.cmp(&Big::from_u64(1).shl(FRAC - 127)) == Ordering::Less,
                    "{a} {d}"
                );
            }
        }
    }

    /// `sin`, `cos`, `-sin`, `-cos` of zero, by the quarter.
    fn at_quarter(k: i64, cosine: bool, one: i64) -> i64 {
        [0, one, 0, -one][(k + cosine as i64).rem_euclid(4) as usize]
    }

    /// A whole number of quarter turns gives 0, 1 or -1 exactly, in every
    /// mode and on both sides of zero, many turns away included.
    #[test]
    fn quarter_turns_are_exact() {
        for m in MODES {
            for k in -9i64..=9 {
                for f in 2..=62u32 {
                    let one: i64 = 1 << f;
                    for far in [0, (i64::MAX / one - 3).max(0)] {
                        let Some(raw) = (one / 4).checked_mul(k + 4 * far.min(i64::MAX / 8)) else {
                            continue;
                        };
                        for cosine in [false, true] {
                            assert_eq!(
                                fx_sin_cos_turns(raw, f, cosine, m),
                                at_quarter(k, cosine, one),
                                "fx {f} {raw} {cosine} {m:?}"
                            );
                        }
                        let pair = (at_quarter(k, false, one), at_quarter(k, true, one));
                        assert_eq!(fx_sin_cos_turns_pair(raw, f, m), pair, "fx {f} {raw}");
                    }
                }
                // Below two fraction bits every value is a whole number of
                // quarter turns: of half turns for one bit, of turns for none.
                for (f, per) in [(0u32, 4), (1, 2)] {
                    let (raw, one) = (k, 1 << f);
                    for cosine in [false, true] {
                        assert_eq!(
                            fx_sin_cos_turns(raw, f, cosine, m),
                            at_quarter(per * k, cosine, one),
                            "fx {f} {raw} {cosine}"
                        );
                    }
                }
                for d in 0..=18u32 {
                    let one = 10i64.pow(d);
                    // A quarter of the scale is a whole number from two
                    // decimals, a half from one.
                    let (step, per) = match d {
                        0 => (1, 4),
                        1 => (5, 2),
                        _ => (one / 4, 1),
                    };
                    for far in [0, i64::MAX / one / 2] {
                        let Some(raw) = step.checked_mul(k).and_then(|r| {
                            r.checked_add(if k < 0 { -far * one } else { far * one })
                        }) else {
                            continue;
                        };
                        for cosine in [false, true] {
                            assert_eq!(
                                dec_sin_cos_turns(raw, d, cosine, m),
                                at_quarter(per * k, cosine, one),
                                "dec {d} {raw} {cosine} {m:?}"
                            );
                        }
                        let pair = (
                            at_quarter(per * k, false, one),
                            at_quarter(per * k, true, one),
                        );
                        assert_eq!(dec_sin_cos_turns_pair(raw, d, m), pair, "dec {d} {raw}");
                    }
                }
            }
        }
    }

    /// One column per mode: Floor, Ceil, Trunc, then the three nearest.
    /// The true values are in the comments.
    #[test]
    fn turns_round_once_in_every_mode() {
        type Row = (bool, bool, i64, [i64; 6]);
        // (fx, cosine, raw, results).
        let rows: [Row; 15] = [
            // sin(1/8 turn) = 3037000499.98 steps
            (
                true,
                false,
                1 << 29,
                [
                    3037000499, 3037000500, 3037000499, 3037000500, 3037000500, 3037000500,
                ],
            ),
            // sin(1/16 turn) = 1643612826.73 steps
            (
                true,
                false,
                1 << 28,
                [
                    1643612826, 1643612827, 1643612826, 1643612827, 1643612827, 1643612827,
                ],
            ),
            // cos(1/16 turn) = 3968032377.58 steps
            (
                true,
                true,
                1 << 28,
                [
                    3968032377, 3968032378, 3968032377, 3968032378, 3968032378, 3968032378,
                ],
            ),
            // the cosine is even
            (
                true,
                true,
                -(1 << 28),
                [
                    3968032377, 3968032378, 3968032377, 3968032378, 3968032378, 3968032378,
                ],
            ),
            // the sine is odd: the magnitude is rounded, then the sign applied
            (
                true,
                false,
                -(1 << 28),
                [
                    -1643612827,
                    -1643612826,
                    -1643612826,
                    -1643612827,
                    -1643612827,
                    -1643612827,
                ],
            ),
            // cos(3/8 turn) = -3037000499.98 steps
            (
                true,
                true,
                3 << 29,
                [
                    -3037000500,
                    -3037000499,
                    -3037000499,
                    -3037000500,
                    -3037000500,
                    -3037000500,
                ],
            ),
            // five turns further
            (
                true,
                true,
                43 << 29,
                [
                    -3037000500,
                    -3037000499,
                    -3037000499,
                    -3037000500,
                    -3037000500,
                    -3037000500,
                ],
            ),
            // sin(0.125 turn) = 0.707106781186547...
            (
                false,
                false,
                125_000_000_000,
                [
                    707_106_781_186,
                    707_106_781_187,
                    707_106_781_186,
                    707_106_781_187,
                    707_106_781_187,
                    707_106_781_187,
                ],
            ),
            // the sine is odd
            (
                false,
                false,
                -125_000_000_000,
                [
                    -707_106_781_187,
                    -707_106_781_186,
                    -707_106_781_186,
                    -707_106_781_187,
                    -707_106_781_187,
                    -707_106_781_187,
                ],
            ),
            // cos(0.375 turn) = -0.707106781186547...
            (
                false,
                true,
                375_000_000_000,
                [
                    -707_106_781_187,
                    -707_106_781_186,
                    -707_106_781_186,
                    -707_106_781_187,
                    -707_106_781_187,
                    -707_106_781_187,
                ],
            ),
            // sin(0.0625 turn) = 0.382683432365089...
            (
                false,
                false,
                62_500_000_000,
                [
                    382_683_432_365,
                    382_683_432_366,
                    382_683_432_365,
                    382_683_432_365,
                    382_683_432_365,
                    382_683_432_365,
                ],
            ),
            // cos(0.0625 turn) = 0.923879532511286...
            (
                false,
                true,
                62_500_000_000,
                [
                    923_879_532_511,
                    923_879_532_512,
                    923_879_532_511,
                    923_879_532_511,
                    923_879_532_511,
                    923_879_532_511,
                ],
            ),
            // sin(0.7 turn) = -0.951056516295153...
            (
                false,
                false,
                700_000_000_000,
                [
                    -951_056_516_296,
                    -951_056_516_295,
                    -951_056_516_295,
                    -951_056_516_295,
                    -951_056_516_295,
                    -951_056_516_295,
                ],
            ),
            // cos(0.2 turn) = 0.309016994374947...
            (
                false,
                true,
                200_000_000_000,
                [
                    309_016_994_374,
                    309_016_994_375,
                    309_016_994_374,
                    309_016_994_375,
                    309_016_994_375,
                    309_016_994_375,
                ],
            ),
            // seven turns further
            (
                false,
                true,
                7_200_000_000_000,
                [
                    309_016_994_374,
                    309_016_994_375,
                    309_016_994_374,
                    309_016_994_375,
                    309_016_994_375,
                    309_016_994_375,
                ],
            ),
        ];
        for (fx, cosine, raw, want) in rows {
            for (m, w) in MODES.into_iter().zip(want) {
                let (got, pair) = if fx {
                    (
                        fx_sin_cos_turns(raw, FX_ROW, cosine, m),
                        fx_sin_cos_turns_pair(raw, FX_ROW, m),
                    )
                } else {
                    (
                        dec_sin_cos_turns(raw, DEC_ROW, cosine, m),
                        dec_sin_cos_turns_pair(raw, DEC_ROW, m),
                    )
                };
                assert_eq!(got, w, "{fx} {cosine} {raw} {m:?}");
                assert_eq!(if cosine { pair.1 } else { pair.0 }, w, "pair {raw} {m:?}");
            }
        }
    }

    /// One reduction gives the two values of the separate calls, in
    /// radians.
    #[test]
    fn the_pair_is_the_two_calls() {
        let mut x = 0x9e37_79b9_7f4a_7c15u64;
        let mut raws = std::vec![0, 1, -1, 2, 1000, -1000, i64::MAX, i64::MIN];
        for _ in 0..200 {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            raws.push(x as i64 >> (x % i64::BITS as u64));
        }
        for raw in raws {
            for m in MODES {
                for f in [0, 1, 7, 16, 62] {
                    let want = (fx_sin_cos(raw, f, false, m), fx_sin_cos(raw, f, true, m));
                    assert_eq!(fx_sin_cos_pair(raw, f, m), want, "fx {f} {raw} {m:?}");
                }
                for d in [0, 1, 4, 18] {
                    let want = (dec_sin_cos(raw, d, false, m), dec_sin_cos(raw, d, true, m));
                    assert_eq!(dec_sin_cos_pair(raw, d, m), want, "dec {d} {raw} {m:?}");
                }
            }
        }
    }
}
