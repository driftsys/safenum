//! The arctangent of a quotient: the two arguments are brought to the
//! first octant, the quotient is rotated by a tabulated angle to within
//! 1/128, and the rest is a short series whose leading term is an exact
//! division. See `docs/math/atan.md` for the derivation of the bound.

use crate::Rounding;
use crate::convert::{Reciprocal, at, recip34, shr_round, to_i32};
use crate::pow::{Scale, dec_scale, fx_scale};
use crate::trig::{high3, poly, sat_sub};
use crate::wide::U128;

/// `atan(i / 64) * 2^64`, rounded, for `i` in `0..=64`.
const ATAN_TABLE: [u64; 65] = [
    0x0000000000000000,
    0x03ffeaab776e5357,
    0x07ff556eea5d892a,
    0x0bfdc0c2186d14fd,
    0x0ffaaddb967ef4e3,
    0x13f59f0e7c559d6b,
    0x17ee182602f10e8c,
    0x1be39ebe6f07c37e,
    0x1fd5ba9aac2f6dc6,
    0x23c3f5f6086e4dc9,
    0x27adddd18cc4d8b1,
    0x2b93023c7d84d3bf,
    0x2f72f6979cb6044d,
    0x334d51d2d90c4c3a,
    0x3721aea524c14409,
    0x3aefabbe40ae6ce3,
    0x3eb6ebf25901bac5,
    0x4277165f618d8963,
    0x462fd68c2fc5e098,
    0x49e0dc815fbd16f9,
    0x4d89dcdc1faf2f35,
    0x512a90db0abc26a3,
    0x54c2b6654735276d,
    0x5852100c273f8659,
    0x5bd86507937bc23a,
    0x5f55812d8ecfdd6a,
    0x62c934e5286c95b7,
    0x6633551535ac619e,
    0x6993bb0f308ff2db,
    0x6cea44769971b1ae,
    0x7036d3253b27be34,
    0x73794d0cb04d425d,
    0x76b19c1586ed3da3,
    0x79dfadfc5d68d10e,
    0x7d03742d50505f2e,
    0x801ce39e0d205c9a,
    0x832bf4a6d9867e2a,
    0x8630a2dada1ed066,
    0x892aecdfde9547b5,
    0x8c1ad445f3e09b8c,
    0x8f005d5ef7f59f9b,
    0x91db8f1664f350e2,
    0x94ac72c9847186f6,
    0x97731420365e538c,
    0x9a2f80e671bdda20,
    0x9ce1c8e6a0b8cdba,
    0x9f89fdc4f4b7a1ed,
    0xa22832dbcadaae09,
    0xa4bc7d1934f70924,
    0xa746f2ddb7602294,
    0xa9c7abdc4830f5c9,
    0xac3ec0fb997dd6a2,
    0xaeac4c38b4d8c080,
    0xb110688aebdc6f6a,
    0xb36b31c91f043691,
    0xb5bcc49059ecc4b0,
    0xb8053e2bc2319e74,
    0xba44bc7dd470782f,
    0xbc7b5deae98af281,
    0xbea94144fd049aac,
    0xc0ce85b8ac526641,
    0xc2eb4abb661628b6,
    0xc4ffaffabf8fbd55,
    0xc70bd54ce602ee14,
    0xc90fdaa22168c235,
];
/// `2^64 / (2k + 3)`, rounded, for `k` in `0..=3`: the coefficients of
/// `(1 - atan(u) / u) / u^2` in `u^2`, with alternating signs.
const ATAN_POLY: [u64; 4] = [
    0x5555555555555555,
    0x3333333333333333,
    0x2492492492492492,
    0x1c71c71c71c71c72,
];
/// `pi / 2 * 2^126`, rounded down.
const HALF_PI: U128 = U128 {
    hi: 0x6487ed5110b4611a,
    lo: 0x62633145c06e0e68,
};

/// `1 / (2 pi) * 2^130`, rounded down.
const INV_TAU: U128 = U128 {
    hi: 0xa2f9836e4e441529,
    lo: 0xfc2757d1f534ddc0,
};

const ZERO: U128 = U128 { hi: 0, lo: 0 };

const fn wide(lo: u64) -> U128 {
    U128 { hi: 0, lo }
}

/// `scale * atan(n / dn)` as an interval in units of 2^-62 of a step, for
/// `n / dn <= 1/128`, `scale * n <= 2^60` and `0 < dn <= 2^38`.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "scale * n <= 2^60 by the precondition; w / 2^62 <= 2^60"
)]
const fn small(n: u64, dn: u64, scale: Scale) -> (U128, U128) {
    // The leading term scale * n / dn with 52 fractional bits: one division
    // of a 112-bit value by the reciprocal of dn. The early return is
    // unreachable: dn is not zero.
    let p = scale.value as u64 * n;
    let Some(by) = Reciprocal::of(dn) else {
        return (ZERO, ZERO);
    };
    let (q, rem) = by.div_rem_wide((p as u128) << 52);
    // The quotient is below 2^112: shifted by 10 bits it has its integer
    // part from bit 62.
    #[expect(
        clippy::cast_possible_truncation,
        reason = "the two casts take the high and the low limb of q * 2^10"
    )]
    let w = U128 {
        hi: (q >> 54) as u64,
        lo: (q << 10) as u64,
    };
    let top = if rem != 0 { w.add(wide(1 << 10)) } else { w };
    // u = n / dn in units of 2^-64, from the leading term: w * 2^bits /
    // scale is u in units of 2^-(62 + bits).
    let u = w.mul_shr(scale.recip, 127).shl(2).shr(scale.bits).lo;
    // atan(u) = u (1 - z P(z)) with z = u^2: the correction is positive.
    let z = U128::mul(u, u).hi;
    let t = U128::mul(z, poly(&ATAN_POLY, z)).hi;
    let delta = w.mul_shr(wide(t), 64);
    let err = wide(w.shr(62).lo + 2);
    (
        sat_sub(w, delta.add(err)),
        sat_sub(top, sat_sub(delta, err)),
    )
}

/// `floor(128 lo / hi)` for `lo <= hi <= 2^31`, `hi` not zero: at most 128.
///
/// One division of 32 bits. Up to `hi < 2^25` it is the division itself.
/// Above, `128 lo` does not fit, so the divisor loses its low bits in its
/// place: it keeps at least 24 bits, the quotient is then too large by
/// less than `128 * 2^-24`, at most one once rounded down, and one
/// comparison takes that back. The zero of a division by zero is
/// unreachable: the divisor keeps the top bit of `hi`.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "hi <= 2^31 has 32 leading zeros at least, so what is taken from 7 is at most 7; q <= 129, so q * hi < 2^39; q is not zero when it is above the quotient"
)]
pub(crate) const fn quotient7(lo: u64, hi: u64) -> u64 {
    // The room above hi in 32 bits, at most the seven bits of the quotient:
    // seven less what is missing of them.
    let a = 7 - 39u32.saturating_sub(hi.leading_zeros());
    #[expect(
        clippy::cast_possible_truncation,
        reason = "lo << a <= hi << a < 2^32, since a is at most the room above hi"
    )]
    let (n, d) = ((lo << a) as u32, (hi >> (7 - a)) as u32);
    let q = match n.checked_div(d) {
        Some(q) => q as u64,
        None => 0,
    };
    if q * hi > lo << 7 { q - 1 } else { q }
}

/// `scale * atan2(lo, hi)`, the angle of the point `(hi, lo)` moved to its
/// octant, as an interval in units of 2^-62 of a step: `lo <= hi`, `hi` in
/// `1..=2^31`. With `swap` the point is `(lo, hi)`; with `flip` its
/// abscissa is negative.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "lo <= hi <= 2^31 gives twice <= 128 and i <= 64: the products are at most 2^37 and the divisor at most 2^38; s is a u32; turns is 0, 1 or 2"
)]
pub(crate) const fn angle(lo: u64, hi: u64, swap: bool, flip: bool, scale: Scale) -> (U128, U128) {
    let s = scale.value as u64;
    // i = round(64 lo / hi), and the rest of the rotation by atan(i / 64):
    // tan = (64 lo - i hi) / (64 hi + i lo), at most 1/128 in magnitude,
    // negative when the doubled quotient is odd.
    let twice = quotient7(lo, hi);
    let i = (twice + 1) >> 1;
    let n = (lo << 6).abs_diff(i * hi);
    let (rest_low, rest_high) = small(n, (hi << 6) + i * lo, scale);
    // The tabulated angle, rounded to 2^-64: within scale / 8 units, and
    // one for the shift.
    let (table_low, table_high) = match at(&ATAN_TABLE, i as usize) {
        Some(a) if i != 0 => {
            let t = U128::mul(s, a).shr(2);
            let err = wide((s >> 3) + 2);
            (sat_sub(t, err), t.add(err))
        }
        _ => (ZERO, ZERO),
    };
    let (low, high) = if twice & 1 == 1 {
        (sat_sub(table_low, rest_high), sat_sub(table_high, rest_low))
    } else {
        (table_low.add(rest_low), table_high.add(rest_high))
    };
    // The octant: the angle itself, pi/2 minus it, pi/2 plus it, or pi
    // minus it. pi/2 is rounded down, to less than two units.
    let quarter = HALF_PI.mul_shr(wide(s), 64);
    let turns = flip as u32 + (flip ^ swap) as u32;
    let base = match turns {
        0 => ZERO,
        1 => quarter,
        _ => quarter.shl(1),
    };
    let base_high = base.add(wide(2 * turns as u64));
    if flip ^ swap {
        (sat_sub(base, high), sat_sub(base_high, low))
    } else {
        (base.add(low), base_high.add(high))
    }
}

/// The largest scale that the short kernel serves: `Fx32<16>`, and
/// `Dec32<4>` below it.
pub(crate) const SHORT_SCALE: u32 = 1 << 16;
/// `pi / 2 * 2^45`, rounded down.
const SHORT_HALF_PI: u64 = HALF_PI.hi >> 17;
/// The error of [`angle_short`], in units of 2^-45 of a radian.
pub(crate) const SHORT_ERR: u64 = 6;
/// A quotient, in units of 2^-64, that has no bit from this one on is
/// below `2^-13`: a point beside the positive `x` axis then takes
/// [`beside_zero`].
const SHORT_TINY: u32 = 51;
/// The error of [`beside_zero`], in units of 2^-59 of a radian.
const TINY_ERR: u64 = 2;

/// `floor(n * 2^64 / dn)`, for `n / dn <= 1/128`, `n <= 2^30` and
/// `64 <= dn <= 2^38`: the quotient in units of 2^-64, exactly, so that it
/// depends on `n / dn` only. Products of 64 bits only.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "sh is in 25..=57; n <= 2^30 and v < 2^34; the shifted values are below 2^64, as the comments show"
)]
pub(crate) const fn quotient_short(n: u64, dn: u64) -> u64 {
    // v is 2^97 / (dn * 2^sh), less at most 2^-32 of it: n * v is the
    // quotient u in units of 2^-(97 - sh), below 2^(90 - sh) since
    // u <= 2^-7.
    let sh = dn.leading_zeros();
    let v = recip34(dn << sh);
    let p = n * v;
    let u0 = if sh >= 33 {
        p << (sh - 33)
    } else {
        p >> (33 - sh)
    };
    // u0 is not above u * 2^64, and below it by at most 2^25 + 1. What is
    // left, n * 2^64 - u0 * dn, is then at most dn * (2^25 + 1), below
    // 2^64: computed modulo 2^64, it is exact. Its quotient by dn is taken
    // with the same reciprocal, on its top bits: r * 2^(sh - 26) is below
    // 2^38 * (2^25 + 1), and its quotient by dn * 2^sh is the one of r by
    // dn in units of 2^-26. Only dn = 2^38 has sh = 25, and n is then zero.
    let r = u0.wrapping_mul(dn).wrapping_neg();
    let u1 = u0 + ((((r << sh.saturating_sub(26)) >> 34) * v) >> 37);
    // u1 is the floor or one below it: what is left is below twice dn, and
    // tells which.
    if u1.wrapping_mul(dn).wrapping_neg() >= dn {
        u1 + 1
    } else {
        u1
    }
}

/// `atan(u)` in units of 2^-45, for `u <= 2^-7` in units of 2^-64: within
/// 1.2 units.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "uh <= 2^31, z <= 2^32 and zz <= 2^18: the products fit; the second term is far below the first, and the correction far below u"
)]
const fn series_short(u: u64) -> u64 {
    // atan(u) = u - u (z / 3 - z^2 / 5), with z = u^2 in units of 2^-46.
    let uh = u >> 26;
    let z = (uh * uh) >> 30;
    let zz = ((z >> 16) * (z >> 16)) >> 14;
    let w = ((z * 0x5555_5555) >> 32) - ((zz * 0x3333_3333) >> 32);
    (u >> 19) - ((uh * w) >> 39)
}

/// The rotation of [`angle`]: the doubled index of the table, and the
/// tangent of the rest in units of 2^-64.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "as in angle: the products are at most 2^37 and the divisor at most 2^38"
)]
const fn rotation_short(lo: u64, hi: u64) -> (u64, u64) {
    let twice = quotient7(lo, hi);
    let i = (twice + 1) >> 1;
    let n = (lo << 6).abs_diff(i * hi);
    (twice, quotient_short(n, (hi << 6) + i * lo))
}

/// The angle of the point moved to its octant as in [`angle`], in units of
/// 2^-45 of a radian, from its rotation: within [`SHORT_ERR`] units of the
/// true angle.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "the table and the rest are below 2^45, and the base at most pi * 2^45"
)]
pub(crate) const fn angle_short(twice: u64, u: u64, swap: bool, flip: bool) -> u64 {
    let rest = series_short(u);
    let table = match at(&ATAN_TABLE, ((twice + 1) >> 1) as usize) {
        Some(a) => a >> 19,
        None => 0,
    };
    // An odd doubled quotient has an index of one at least: the table is
    // then above the rest.
    let a = if twice & 1 == 1 {
        table.saturating_sub(rest)
    } else {
        table + rest
    };
    let base = (flip as u64 + (flip ^ swap) as u64) * SHORT_HALF_PI;
    if flip ^ swap {
        base.saturating_sub(a)
    } else {
        base + a
    }
}

/// The mode that rounds the magnitude of a result whose sign is
/// `negative`: the directed modes are exchanged for a negative result.
const fn for_magnitude(negative: bool, mode: Rounding) -> Rounding {
    match (negative, mode) {
        (true, Rounding::Floor) => Rounding::Ceil,
        (true, Rounding::Ceil) => Rounding::Floor,
        (_, m) => m,
    }
}

/// The magnitude that `mode` reads, from the angle and its error in the
/// same unit of a radian, in that unit of a step: the angle less its error
/// for a magnitude rounded down, plus its error for one rounded up, and
/// the angle itself for a nearest mode.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "the scale is at most 2^16 and the angle below 2^47: the product is below 2^63, and the error times the scale below 2^19"
)]
const fn picked_short(a: u64, err: u64, scale: u32, mode: Rounding) -> u64 {
    let (mid, err) = (a * scale as u64, err * scale as u64);
    match mode {
        Rounding::Floor | Rounding::Trunc => mid.saturating_sub(err),
        Rounding::Ceil => mid + err,
        Rounding::NearestTiesAway | Rounding::NearestTiesEven | Rounding::NearestTiesUp => mid,
    }
}

/// An angle in steps of the format, from its magnitude in units of
/// `2^-bits` of a step, below 2^63, the mode for the magnitude and its
/// sign.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "r is at most 2^18, far from i64::MIN"
)]
const fn finish_short(negative: bool, value: u64, bits: u32, mode: Rounding) -> Option<i32> {
    let r = shr_round(value.cast_signed(), bits, mode);
    to_i32(if negative { -r } else { r })
}

/// `atan(u)` in units of 2^-59, for `u` below 2^-13 in units of 2^-64:
/// within [`TINY_ERR`] units, and not above `u`. Beside the positive `x`
/// axis the angle is the quotient less `u^3 / 3`, far below one step: at
/// this precision a quotient that is a whole number of steps gives that
/// number, or one less in a mode that rounds the magnitude down.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "u < 2^51: uh < 2^31, z < 2^30 and c < 2^61, which is u^3 / 3 in units of 2^-100, far below u"
)]
const fn beside_zero(u: u64) -> u64 {
    let uh = u >> 20;
    let z = (uh * uh) >> 32;
    let c = uh * ((z * 0x5555_5555) >> 32);
    (u >> 5) - (c >> 41)
}

/// [`atan2`] for a scale up to [`SHORT_SCALE`], after its exact cases.
const fn atan2_short(
    lo: u64,
    hi: u64,
    swap: bool,
    y: i32,
    x: i32,
    s: u32,
    mode: Rounding,
) -> Option<i32> {
    let (twice, u) = rotation_short(lo, hi);
    let (negative, flip) = (y.is_negative(), x.is_negative());
    let mode = for_magnitude(negative, mode);
    if twice == 0 && !flip && !swap && u >> SHORT_TINY == 0 {
        let value = picked_short(beside_zero(u), TINY_ERR, s, mode);
        return finish_short(negative, value, 59, mode);
    }
    let value = picked_short(angle_short(twice, u, swap, flip), SHORT_ERR, s, mode);
    finish_short(negative, value, 45, mode)
}

/// An angle in radians times `1 / (2 pi)`, both in units of 2^-45 of a
/// step, for an angle below 2^63. The constant is rounded down and the
/// product is short of the high half by two at most: the result is short
/// by less than two units, and an upper end gets them back.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "the turns are below the radians, below 2^63"
)]
const fn in_turns_short(value: u64, upper: bool) -> u64 {
    // INV_TAU.hi is 1 / (2 pi) in units of 2^-66.
    let turns = high3(value, INV_TAU.hi) >> 2;
    if upper { turns + 2 } else { turns }
}

/// [`atan2_turns`] for a scale up to [`SHORT_SCALE`], after its exact
/// cases.
const fn turns_short(
    lo: u64,
    hi: u64,
    swap: bool,
    y: i32,
    x: i32,
    s: u32,
    mode: Rounding,
) -> Option<i32> {
    let (twice, u) = rotation_short(lo, hi);
    let negative = y.is_negative();
    let mode = for_magnitude(negative, mode);
    let value = picked_short(
        angle_short(twice, u, swap, x.is_negative()),
        SHORT_ERR,
        s,
        mode,
    );
    let turns = in_turns_short(value, matches!(mode, Rounding::Ceil));
    finish_short(negative, turns, 45, mode)
}

/// `atan2(y, x)` in steps of the format: `None` for `y = x = 0` and when
/// the result does not fit.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "over <= ay, and ax + over is the larger magnitude, at most 2^31; r is at most pi * 2^30, far from i64::MIN"
)]
const fn atan2(y: i32, x: i32, scale: Scale, mode: Rounding) -> Option<i32> {
    let (ay, ax) = (y.unsigned_abs() as u64, x.unsigned_abs() as u64);
    // The larger magnitude divides the smaller: `over` is what |y| has above
    // |x|, zero on the diagonal, which is computed without the swap.
    let over = ay.saturating_sub(ax);
    let swap = over != 0;
    let (lo, hi) = (ay - over, ax + over);
    if hi == 0 {
        return None;
    }
    if y == 0 && x.is_positive() {
        return Some(0);
    }
    if scale.value <= SHORT_SCALE {
        return atan2_short(lo, hi, swap, y, x, scale.value, mode);
    }
    let (low, high) = angle(lo, hi, swap, x.is_negative(), scale);
    rounded(y.is_negative(), low, high, mode)
}

/// The end of the interval of a magnitude that `mode` reads, for a result
/// whose sign is `negative`, and the mode to round the magnitude with:
/// the directed modes are exchanged for a negative result.
const fn picked(negative: bool, low: U128, high: U128, mode: Rounding) -> (U128, Rounding) {
    let mode = match (negative, mode) {
        (true, Rounding::Floor) => Rounding::Ceil,
        (true, Rounding::Ceil) => Rounding::Floor,
        (_, m) => m,
    };
    let value = match mode {
        Rounding::Floor | Rounding::Trunc => low,
        Rounding::Ceil => high,
        // The middle of the interval; the tie rule is applied to the
        // magnitude. No true result is a tie.
        Rounding::NearestTiesAway | Rounding::NearestTiesEven | Rounding::NearestTiesUp => {
            low.add(high).shr(1)
        }
    };
    (value, mode)
}

/// An angle in steps of the format, from its magnitude in units of 2^-62
/// of a step, the mode for the magnitude and its sign: `None` when it does
/// not fit.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "r is at most pi * 2^30, far from i64::MIN"
)]
const fn finish(negative: bool, value: U128, mode: Rounding) -> Option<i32> {
    // At most pi * 2^30 steps.
    let r = value.shr_round(62, mode).lo.cast_signed();
    let r = if negative { -r } else { r };
    to_i32(r)
}

/// An angle in steps of the format, from the interval of its magnitude in
/// units of 2^-62 of a step and its sign, rounded per `mode`: `None` when
/// it does not fit.
const fn rounded(negative: bool, low: U128, high: U128, mode: Rounding) -> Option<i32> {
    let (value, mode) = picked(negative, low, high, mode);
    finish(negative, value, mode)
}

/// The angle of the point `(x, y)` in eighths of a turn, where it is a
/// whole number of them: on an axis or on a diagonal. `None` elsewhere,
/// and at the origin.
#[expect(clippy::arithmetic_side_effects, reason = "k is at most 4")]
pub(crate) const fn eighths(y: i64, x: i64) -> Option<i64> {
    let k = if y == 0 {
        if x.is_positive() {
            0
        } else if x.is_negative() {
            4
        } else {
            return None;
        }
    } else if x == 0 {
        2
    } else if y.unsigned_abs() == x.unsigned_abs() {
        if x.is_negative() { 3 } else { 1 }
    } else {
        return None;
    };
    Some(if y.is_negative() { -k } else { k })
}

/// `atan2(y, x)` in turns, in steps of the format: `None` for `y = x = 0`.
/// On an axis or a diagonal the result is a whole number of eighths of a
/// turn, rounded once; elsewhere it is the angle in radians times `1 / (2
/// pi)`, as an interval.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "over <= ay, and ax + over is the larger magnitude, at most 2^31; k is at most 4 in magnitude and the scale below 2^31"
)]
const fn atan2_turns(y: i32, x: i32, scale: Scale, mode: Rounding) -> Option<i32> {
    if let Some(k) = eighths(y as i64, x as i64) {
        // k / 8 turn, exactly: at most half the scale in magnitude.
        return to_i32(shr_round(k * scale.value as i64, 3, mode));
    }
    let (ay, ax) = (y.unsigned_abs() as u64, x.unsigned_abs() as u64);
    let over = ay.saturating_sub(ax);
    let (lo, hi) = (ay - over, ax + over);
    if hi == 0 {
        return None;
    }
    if scale.value <= SHORT_SCALE {
        return turns_short(lo, hi, over != 0, y, x, scale.value, mode);
    }
    let (low, high) = angle(lo, hi, over != 0, x.is_negative(), scale);
    // Only the end that the mode reads is brought to turns.
    let negative = y.is_negative();
    let (value, mode) = picked(negative, low, high, mode);
    finish(
        negative,
        in_turns(value, matches!(mode, Rounding::Ceil)),
        mode,
    )
}

/// An angle in radians times `1 / (2 pi)`, both in units of 2^-62 of a
/// step. The constant is rounded down, and so is the product, which is
/// then short by less than two units: an upper end gets them back, so that
/// it stays an upper end.
const fn in_turns(value: U128, upper: bool) -> U128 {
    let turns = value.mul_shr(INV_TAU, 127).shr(3);
    if upper { turns.add(wide(2)) } else { turns }
}

/// `atan2(y, x)` for two raw values of `Fx32<F>`, as a raw value of the
/// same format.
pub(crate) const fn fx_atan2(y: i32, x: i32, f: u32, mode: Rounding) -> Option<i32> {
    atan2(y, x, fx_scale(f), mode)
}

/// `atan2(y, x)` for two raw values of `Dec32<D>`.
pub(crate) const fn dec_atan2(y: i32, x: i32, d: usize, mode: Rounding) -> Option<i32> {
    match dec_scale(d) {
        Some(scale) => atan2(y, x, scale, mode),
        None => None,
    }
}

/// `atan2(y, x)` in turns for two raw values of `Fx32<F>`, as a raw value
/// of the same format.
pub(crate) const fn fx_atan2_turns(y: i32, x: i32, f: u32, mode: Rounding) -> Option<i32> {
    atan2_turns(y, x, fx_scale(f), mode)
}

/// `atan2(y, x)` in turns for two raw values of `Dec32<D>`.
pub(crate) const fn dec_atan2_turns(y: i32, x: i32, d: usize, mode: Rounding) -> Option<i32> {
    match dec_scale(d) {
        Some(scale) => atan2_turns(y, x, scale, mode),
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
    use crate::big::{Big, FRAC, atan_ratio, atan2_ref, pi, round_at};
    use std::cmp::Ordering;

    const MODES: [Rounding; 6] = [
        Rounding::Floor,
        Rounding::Ceil,
        Rounding::Trunc,
        Rounding::NearestTiesAway,
        Rounding::NearestTiesEven,
        Rounding::NearestTiesUp,
    ];

    fn big(v: U128) -> Big {
        Big(std::vec![v.lo, v.hi])
    }

    /// Fx32<F> for `fx`, Dec32<D> otherwise.
    fn format(fx: bool, n: u32) -> Scale {
        if fx {
            fx_scale(n)
        } else {
            match dec_scale(n as usize) {
                Some(s) => s,
                None => fx_scale(0),
            }
        }
    }

    /// Every constant is the documented value, recomputed by the reference.
    #[test]
    fn tables_are_the_documented_values() {
        for i in 0..=64u64 {
            assert_eq!(
                ATAN_TABLE[i as usize] as u128,
                round_at(&atan_ratio(i, 64), 64),
                "{i}"
            );
        }
        for k in 0..4u64 {
            let want = round_at(&Big::real(1).div_u64(2 * k + 3), 64);
            assert_eq!(ATAN_POLY[k as usize] as u128, want, "{k}");
        }
        let half_pi = pi().shr(1).shr(FRAC - 126).low_u128();
        assert_eq!((HALF_PI.hi as u128) << 64 | HALF_PI.lo as u128, half_pi);
    }

    #[test]
    fn small_starts_from_the_exact_quotient() {
        let unit = |steps: u64| wide(steps).shl(62);
        for (fx, n) in [(true, 16), (true, 30), (false, 4), (false, 9)] {
            let scale = format(fx, n);
            // A zero rest is zero, exactly.
            assert_eq!(small(0, 64, scale), (ZERO, ZERO));
            assert_eq!(small(0, 1 << 38, scale), (ZERO, ZERO));
        }
        // 2^16 / 256 = 256 steps exactly, less a correction of 256 / (3 *
        // 2^16) = 0.0013 step: strictly between 255 and 256.
        let (low, high) = small(1, 256, format(true, 16));
        assert!(unit(255).lt(low) && low.lt(high) && high.lt(unit(256)));
        // The correction is 0.001302 step, that is 1 398 088 units of 2^-30.
        let delta = unit(256).sub(high).shr(32).lo as u128;
        assert!(delta > 1_398_000 && delta < 1_398_200, "{delta}");
        // 10^4 / 400 = 25 steps exactly; the correction is 25 / (3 * 400^2).
        let (low, high) = small(1, 400, format(false, 4));
        assert!(unit(24).lt(low) && low.lt(high) && high.lt(unit(25)));
        // An inexact quotient: 10^4 / 300 = 33.33 steps.
        let (low, high) = small(1, 300, format(false, 4));
        assert!(unit(33).lt(low) && low.lt(high) && high.lt(unit(34)));
        // One raw step over the largest divisor, at the scale one: 2^-38
        // step, that is 2^24 units, exact; the correction is below a unit.
        let (low, high) = small(1, 1 << 38, format(true, 0));
        assert_eq!((low, high), (wide((1 << 24) - 2), wide(1 << 24)));
        // An inexact quotient adds a unit of its last bit, 2^10.
        let (low, high) = small(1, 3 << 36, format(true, 0));
        let third = (1u64 << 26) / 3;
        assert_eq!(low, wide(((third >> 10) << 10) - 2));
        assert_eq!(high, wide(((third >> 10) << 10) + (1 << 10)));
    }

    /// The leading term as it was before the reciprocal: the integer part,
    /// then two digits of 26 bits by long division, and the last remainder.
    fn leading_by_long_division(p: u64, dn: u64) -> (U128, bool) {
        let q0 = p / dn;
        let r0 = p - q0 * dn;
        let q1 = (r0 << 26) / dn;
        let r1 = (r0 << 26) - q1 * dn;
        let q2 = (r1 << 26) / dn;
        let r2 = (r1 << 26) - q2 * dn;
        (wide(q0).shl(62).add(wide((q1 << 26) + q2).shl(10)), r2 != 0)
    }

    /// The interval of `small`, rebuilt from the long division: the
    /// division by a reciprocal gives the same leading term and the same
    /// flag, so the same interval, on the whole domain of the kernel.
    #[test]
    fn small_is_the_one_of_the_long_division() {
        let mut state = 0x9e37_79b9_7f4a_7c15u64;
        let mut next = || {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1);
            state >> 11
        };
        let mut seen = [false; 2];
        for (fx, f) in [
            (true, 0),
            (true, 16),
            (true, 30),
            (false, 0),
            (false, 4),
            (false, 9),
        ] {
            let scale = format(fx, f);
            for round in 0..20_000u64 {
                // dn in 64..=2^38, n at most dn / 128 and scale * n <= 2^60.
                let dn = match round % 4 {
                    0 => 64 + next() % 4_096,
                    1 => (1 << 38) - next() % 4_096,
                    _ => 64 + next() % ((1 << 38) - 63),
                };
                let cap = (dn / 128).min((1 << 60) / scale.value as u64);
                let n = match round % 3 {
                    0 => cap,
                    1 => next() % (cap + 1),
                    _ => (next() % 64).min(cap),
                };
                let p = scale.value as u64 * n;
                let (w, inexact) = leading_by_long_division(p, dn);
                seen[inexact as usize] = true;
                let top = if inexact { w.add(wide(1 << 10)) } else { w };
                let u = w.mul_shr(scale.recip, 127).shl(2).shr(scale.bits).lo;
                let z = U128::mul(u, u).hi;
                let t = U128::mul(z, poly(&ATAN_POLY, z)).hi;
                let delta = w.mul_shr(wide(t), 64);
                let err = wide(w.shr(62).lo + 2);
                let want = (
                    sat_sub(w, delta.add(err)),
                    sat_sub(top, sat_sub(delta, err)),
                );
                assert_eq!(small(n, dn, scale), want, "{n} / {dn}, {fx} {f}");
            }
        }
        assert_eq!(seen, [true, true]);
    }

    /// The index of the table is the quotient of the division it replaces,
    /// on every pair up to 300, at the ends of the range, and on pairs
    /// spread over it.
    #[test]
    fn quotient7_is_the_quotient() {
        for hi in 1..=300u64 {
            for lo in 0..=hi {
                assert_eq!(quotient7(lo, hi), (lo << 7) / hi, "{lo} / {hi}");
            }
        }
        let top = 1u64 << 31;
        for hi in [
            top,
            top - 1,
            top - 2,
            (top >> 1) + 1,
            top >> 1,
            0x5555_5555,
            3_037_000_499 >> 1,
        ] {
            for lo in [
                0,
                1,
                2,
                hi / 128,
                hi / 128 + 1,
                hi / 3,
                hi / 2,
                hi / 2 + 1,
                hi - 2,
                hi - 1,
                hi,
            ] {
                assert_eq!(quotient7(lo, hi), (lo << 7) / hi, "{lo} / {hi}");
            }
            // Around each multiple of hi / 128, where the quotient changes.
            for k in 1..=128u64 {
                let at = (k * hi) >> 7;
                for lo in at.saturating_sub(1)..=(at + 1).min(hi) {
                    assert_eq!(quotient7(lo, hi), (lo << 7) / hi, "{lo} / {hi}");
                }
            }
        }
        let mut state = 1u64;
        for _ in 0..200_000 {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            let hi = 1 + (state >> 33) % top;
            let lo = (state.rotate_left(29) >> 20) % (hi + 1);
            assert_eq!(quotient7(lo, hi), (lo << 7) / hi, "{lo} / {hi}");
        }
    }

    /// The error of the middle of the interval against the reference, in
    /// units of 2^-62 of a step, and the allowed half-width; the true
    /// value must lie in the interval.
    fn kernel_error(fx: bool, n: u32, y: i32, x: i32) -> (u128, u128) {
        let scale = format(fx, n);
        let (ay, ax) = (y.unsigned_abs() as u64, x.unsigned_abs() as u64);
        let swap = ay > ax;
        let (lo, hi) = if swap { (ax, ay) } else { (ay, ax) };
        let (low, high) = angle(lo, hi, swap, x < 0, scale);
        let (_, want) = atan2_ref(y as i64, x as i64, scale.value as u64);
        let what = std::format!("{fx} {n} {y} {x}");
        let at = |v: U128| big(v).shl(FRAC - 62);
        assert!(at(low).cmp(&want) != Ordering::Greater, "low {what}");
        assert!(at(high).cmp(&want) != Ordering::Less, "high {what}");
        // Derived in docs/math/atan.md: scale / 8 for the table, scale /
        // 128 for the correction, 2^9 for the 52 bits of the quotient and
        // a few units, on each side.
        let s = scale.value as u128;
        let allowed = s / 8 + s / 128 + 520;
        let width = high.sub(low);
        assert!(
            width.hi == 0 && width.lo as u128 <= 2 * allowed,
            "width {what}"
        );
        let mid = low.add(high).shr(1);
        (at(mid).abs_diff(&want).shr(FRAC - 62).low_u128(), allowed)
    }

    #[test]
    fn kernel_contains_the_true_value() {
        // The worst error, in 65536ths of the allowance: in the formats
        // with a scale below 2^20, where the 52 bits of the quotient
        // dominate, and in the others, where the table does.
        let mut worst = [0u128; 2];
        let mut check = |fx: bool, n: u32, y: i32, x: i32| {
            if y != 0 || x != 0 {
                let (err, allowed) = kernel_error(fx, n, y, x);
                let fine = (format(fx, n).value >> 20 != 0) as usize;
                worst[fine] = worst[fine].max((err << 16) / allowed);
            }
        };
        let mut s = 0x2545_f491_4f6c_dd1du64;
        for fx in [true, false] {
            for n in 0..if fx { 31 } else { 10 } {
                let one = format(fx, n).value as i32;
                let mut pairs = std::vec![
                    (1, 1),
                    (0, -1),
                    (1, 0),
                    (-1, 0),
                    (1, -1),
                    (-1, -1),
                    (1, i32::MAX),
                    (i32::MAX, 1),
                    (i32::MIN, i32::MIN),
                    (i32::MIN, 1),
                    (1, i32::MIN),
                    (i32::MAX, i32::MIN),
                    (i32::MAX, i32::MAX - 1),
                    (1, one),
                    (2, one),
                    (one, 1),
                    (one, one),
                    (-one, 3),
                ];
                // The ends of the intervals of the table: odd multiples of
                // 1/128, and the points just beside them.
                for i in 0..64 {
                    pairs.push((2 * i + 1, 128));
                    pairs.push(((2 * i + 1) << 20, (128 << 20) + 1));
                    pairs.push((((2 * i + 1) << 20) + 1, 128 << 20));
                    pairs.push((i << 24, 1 << 30));
                    // The largest dividend and divisor of the quotient.
                    pairs.push(((2 * i + 1) << 24, i32::MIN));
                }
                for _ in 0..60 {
                    s ^= s << 13;
                    s ^= s >> 7;
                    s ^= s << 17;
                    let (a, b) = (s as i32, (s >> 32) as i32);
                    pairs.push((a, b));
                    pairs.push((a >> (s % 31), b));
                    pairs.push((a, b >> (s % 29)));
                }
                for (y, x) in pairs {
                    check(fx, n, y, x);
                }
            }
        }
        // Recorded in the book.
        // 98.5 % and 93.5 % of the allowance.
        assert!(worst[0] > 64_000 && worst[1] > 60_000, "{worst:?}");
        assert!(worst[1] < 62_500, "{worst:?}");
    }

    #[test]
    fn fixed_cases() {
        for mode in MODES {
            for f in 0..=30 {
                assert_eq!(fx_atan2(0, 0, f, mode), None);
                assert_eq!(fx_atan2(0, 1, f, mode), Some(0));
                assert_eq!(fx_atan2(0, i32::MAX, f, mode), Some(0));
            }
            for d in 0..=9 {
                assert_eq!(dec_atan2(0, 0, d, mode), None);
                assert_eq!(dec_atan2(0, 1, d, mode), Some(0));
                assert_eq!(dec_atan2(0, i32::MAX, d, mode), Some(0));
            }
            assert_eq!(dec_atan2(1, 1, 10, mode), None);
        }
    }

    #[test]
    fn rounds_once_in_every_mode() {
        // Fx32<16>, in steps: pi / 4 = 51471.85; 3 pi / 4 = 154415.56;
        // pi / 2 = 102943.71; pi = 205887.42; atan(3 / 4) = 42172.49;
        // atan2(-4, 3) = -60771.22; atan2(4, -3) = 145116.20; atan(1 / 100)
        // = 655.34; atan2(-7, -2) = -121182.35.
        let cases = [
            (1, 1, [51_471, 51_472, 51_471, 51_472, 51_472, 51_472]),
            (
                -1,
                1,
                [-51_472, -51_471, -51_471, -51_472, -51_472, -51_472],
            ),
            (
                1,
                -1,
                [154_415, 154_416, 154_415, 154_416, 154_416, 154_416],
            ),
            (
                -1,
                -1,
                [-154_416, -154_415, -154_415, -154_416, -154_416, -154_416],
            ),
            (1, 0, [102_943, 102_944, 102_943, 102_944, 102_944, 102_944]),
            (
                -1,
                0,
                [-102_944, -102_943, -102_943, -102_944, -102_944, -102_944],
            ),
            (
                0,
                -1,
                [205_887, 205_888, 205_887, 205_887, 205_887, 205_887],
            ),
            (3, 4, [42_172, 42_173, 42_172, 42_172, 42_172, 42_172]),
            (
                -4,
                3,
                [-60_772, -60_771, -60_771, -60_771, -60_771, -60_771],
            ),
            (
                4,
                -3,
                [145_116, 145_117, 145_116, 145_116, 145_116, 145_116],
            ),
            (1, 100, [655, 656, 655, 655, 655, 655]),
            // The other octants: 163714.93, -163714.93 and -42172.49.
            (
                3,
                -4,
                [163_714, 163_715, 163_714, 163_715, 163_715, 163_715],
            ),
            (
                -3,
                -4,
                [-163_715, -163_714, -163_714, -163_715, -163_715, -163_715],
            ),
            (
                -3,
                4,
                [-42_173, -42_172, -42_172, -42_172, -42_172, -42_172],
            ),
            (
                -7,
                -2,
                [-121_183, -121_182, -121_182, -121_182, -121_182, -121_182],
            ),
        ];
        for (y, x, want) in cases {
            for (mode, w) in MODES.into_iter().zip(want) {
                assert_eq!(fx_atan2(y, x, 16, mode), Some(w), "{y} {x} {mode:?}");
                // The angle depends on the quotient only.
                assert_eq!(
                    fx_atan2(y * 4_096, x * 4_096, 16, mode),
                    Some(w),
                    "{y} {x} {mode:?}"
                );
                // The full kernel gives the same values there.
                assert_eq!(full(y, x, format(true, 16), false, mode), Some(w));
            }
        }
        // Dec32<4>: pi / 4 = 7853.98; pi = 31415.93; atan2(-4, 3) =
        // -9272.95.
        let cases = [
            (1, 1, [7_853, 7_854, 7_853, 7_854, 7_854, 7_854]),
            (0, -1, [31_415, 31_416, 31_415, 31_416, 31_416, 31_416]),
            (-4, 3, [-9_273, -9_272, -9_272, -9_273, -9_273, -9_273]),
        ];
        for (y, x, want) in cases {
            for (mode, w) in MODES.into_iter().zip(want) {
                assert_eq!(dec_atan2(y, x, 4, mode), Some(w), "{y} {x} {mode:?}");
                assert_eq!(full(y, x, format(false, 4), false, mode), Some(w));
            }
        }
    }

    /// Beside zero the leading term is the exact quotient: the arctangent
    /// of `k` raw steps is `k` steps less a correction far below one step.
    #[test]
    fn beside_zero_the_results_are_correctly_rounded() {
        for (fx, n) in [(true, 30), (true, 29), (true, 16), (false, 9), (false, 4)] {
            let scale = format(fx, n);
            let one = scale.value as i32;
            for k in [1i32, 2, 3, 7, 30] {
                for (mode, w) in MODES.into_iter().zip([k - 1, k, k - 1, k, k, k]) {
                    assert_eq!(atan2(k, one, scale, mode), Some(w), "{fx} {n} {k}");
                    assert_eq!(atan2(-k, one, scale, mode), {
                        let m = match mode {
                            Rounding::Floor => -k,
                            Rounding::Ceil | Rounding::Trunc => 1 - k,
                            _ => -k,
                        };
                        Some(m)
                    });
                }
            }
        }
    }

    /// The result is `None` exactly when the value selected by the mode
    /// is outside the format, at both ends.
    #[test]
    fn the_range_ends_at_the_last_value() {
        let (max, min) = (Some(i32::MAX), Some(i32::MIN));
        let next = Some(i32::MIN + 1);
        // Fx32<30>, in steps: 2147483647.05, -2147483647.05, -2147483648.52
        // and 2147483646.05.
        let fx = [
            (17_264, -7_901, [max, None, max, max, max, max]),
            (-17_264, -7_901, [min, next, next, next, next, next]),
            (-35_083, -16_056, [None, min, min, None, None, None]),
            (
                51_237,
                -23_449,
                [
                    Some(i32::MAX - 1),
                    max,
                    Some(i32::MAX - 1),
                    Some(i32::MAX - 1),
                    Some(i32::MAX - 1),
                    Some(i32::MAX - 1),
                ],
            ),
        ];
        for (y, x, want) in fx {
            for (mode, w) in MODES.into_iter().zip(want) {
                assert_eq!(fx_atan2(y, x, 30, mode), w, "{y} {x} {mode:?}");
            }
        }
        // Dec32<9>: -2147483648.97, 2147483647.95 and -2147483647.95.
        let dec = [
            (-72_964, -47_459, [None, min, min, None, None, None]),
            (103_929, -67_600, [max, None, max, None, None, None]),
            (-103_929, -67_600, [min, next, next, min, min, min]),
        ];
        for (y, x, want) in dec {
            for (mode, w) in MODES.into_iter().zip(want) {
                assert_eq!(dec_atan2(y, x, 9, mode), w, "{y} {x} {mode:?}");
            }
        }
        // pi fits up to Fx32<29> and Dec32<8>.
        for mode in MODES {
            assert!(fx_atan2(0, -1, 29, mode).is_some());
            assert!(dec_atan2(0, -1, 8, mode).is_some());
            assert_eq!(fx_atan2(0, -1, 30, mode), None);
            assert_eq!(dec_atan2(0, -1, 9, mode), None);
        }
    }

    /// `floor(2^130 / (2 pi))`, recomputed.
    #[test]
    fn inverse_of_a_turn() {
        let want = recip_turn().shr(FRAC - 130).low_u128();
        assert_eq!((INV_TAU.hi as u128) << 64 | INV_TAU.lo as u128, want);
    }

    /// `1 / (2 pi)`, by the reference.
    fn recip_turn() -> Big {
        crate::big::recip_real(&pi().shl(1))
    }

    /// The eight directions, where the angle is a whole number of eighths
    /// of a turn; nothing elsewhere.
    #[test]
    fn eighths_of_the_eight_directions() {
        use crate::atan::eighths;
        for a in [1, 2, 1000, i64::MAX] {
            assert_eq!(eighths(0, a), Some(0));
            assert_eq!(eighths(a, a), Some(1));
            assert_eq!(eighths(a, 0), Some(2));
            assert_eq!(eighths(a, -a), Some(3));
            assert_eq!(eighths(0, -a), Some(4));
            assert_eq!(eighths(-a, -a), Some(-3));
            assert_eq!(eighths(-a, 0), Some(-2));
            assert_eq!(eighths(-a, a), Some(-1));
        }
        assert_eq!(eighths(i64::MIN, i64::MIN), Some(-3));
        assert_eq!(eighths(i64::MIN, 0), Some(-2));
        assert_eq!(eighths(0, i64::MIN), Some(4));
        for (y, x) in [
            (0, 0),
            (1, 2),
            (2, 1),
            (-1, 2),
            (1, -2),
            (i64::MIN, i64::MAX),
            (3, -4),
        ] {
            assert_eq!(eighths(y, x), None, "{y} {x}");
        }
    }

    /// The origin has no angle, in turns either; and no format is out of
    /// range.
    #[test]
    fn an_upper_end_in_turns_gets_two_units() {
        // 2 pi * 2^62, rounded down: 2 pi radians in units of 2^-62. In
        // turns it is 2^62 less the rounding of the constant and of the
        // product, which is below two units; the upper end is not below.
        let tau = U128 {
            hi: 1,
            lo: 0x921f_b544_42d1_8469,
        };
        let lower = in_turns(tau, false);
        let upper = in_turns(tau, true);
        assert_eq!(lower.hi, 0);
        assert!(lower.lo <= 1 << 62 && lower.lo > (1 << 62) - 2);
        assert_eq!((upper.hi, upper.lo), (0, lower.lo + 2));
        assert!(upper.lo >= 1 << 62);
    }

    #[test]
    fn turns_of_the_origin() {
        for mode in MODES {
            for f in 0..=30 {
                assert_eq!(fx_atan2_turns(0, 0, f, mode), None);
                assert_eq!(fx_atan2_turns(0, 7, f, mode), Some(0));
            }
            for d in 0..=9 {
                assert_eq!(dec_atan2_turns(0, 0, d, mode), None);
                assert_eq!(dec_atan2_turns(0, 7, d, mode), Some(0));
            }
            assert_eq!(dec_atan2_turns(1, 1, 10, mode), None);
            assert_eq!(dec_atan2_turns(1, 2, 10, mode), None);
        }
    }

    /// On an axis or a diagonal the result is the whole number of eighths
    /// of a turn, rounded once: one column per mode (Floor, Ceil, Trunc,
    /// ties away, ties to even, ties up), ties included.
    #[test]
    fn turns_on_the_eight_directions_round_once() {
        type Row = (bool, u32, i32, i32, [i32; 6]);
        // (fx, format, y, x, results).
        let rows: [Row; 17] = [
            // Scale 1: 1/8, 3/8, 1/2, -3/8 and -1/4 of a step.
            (false, 0, 1, 1, [0, 1, 0, 0, 0, 0]),
            (false, 0, 1, -1, [0, 1, 0, 0, 0, 0]),
            (false, 0, 0, -1, [0, 1, 0, 1, 0, 1]),
            (false, 0, -1, -1, [-1, 0, 0, 0, 0, 0]),
            (false, 0, -1, 0, [-1, 0, 0, 0, 0, 0]),
            // Scale 10: 1.25, 3.75, 5, -1.25, 2.5 and -2.5 steps.
            (false, 1, 1, 1, [1, 2, 1, 1, 1, 1]),
            (false, 1, 1, -1, [3, 4, 3, 4, 4, 4]),
            (false, 1, 0, -1, [5, 5, 5, 5, 5, 5]),
            (false, 1, -1, 1, [-2, -1, -1, -1, -1, -1]),
            (false, 1, 1, 0, [2, 3, 2, 3, 2, 3]),
            (false, 1, -1, 0, [-3, -2, -2, -3, -2, -2]),
            // Scale 4: 0.5, -1.5 and 1 step.
            (true, 2, 1, 1, [0, 1, 0, 1, 0, 1]),
            (true, 2, -1, -1, [-2, -1, -1, -2, -2, -1]),
            (true, 2, 1, 0, [1, 1, 1, 1, 1, 1]),
            // Scale 1 in binary: 0.5 and -0.125 step.
            (true, 0, 0, -1, [0, 1, 0, 1, 0, 1]),
            (true, 0, -1, 1, [-1, 0, 0, 0, 0, 0]),
            // Any point of a direction: the largest magnitudes.
            (true, 2, i32::MIN, i32::MIN, [-2, -1, -1, -2, -2, -1]),
        ];
        for (fx, n, y, x, want) in rows {
            for (m, w) in MODES.into_iter().zip(want) {
                let got = if fx {
                    fx_atan2_turns(y, x, n, m)
                } else {
                    dec_atan2_turns(y, x, n as _, m)
                };
                assert_eq!(got, Some(w), "{fx} {n} {y} {x} {m:?}");
            }
        }
        // Where the format holds the eighth, it is returned in every mode.
        for m in MODES {
            for f in 3..=30u32 {
                let eighth: i32 = 1 << (f - 3);
                assert_eq!(fx_atan2_turns(5, 5, f, m), Some(eighth));
                assert_eq!(fx_atan2_turns(5, -5, f, m), Some(3 * eighth));
                assert_eq!(fx_atan2_turns(-5, 0, f, m), Some(-2 * eighth));
                assert_eq!(fx_atan2_turns(0, -5, f, m), Some(4 * eighth));
            }
            for d in 3..=9u32 {
                let eighth = 10i32.pow(d) / 8;
                assert_eq!(dec_atan2_turns(5, 5, d as _, m), Some(eighth));
                assert_eq!(dec_atan2_turns(-5, -5, d as _, m), Some(-3 * eighth));
                assert_eq!(dec_atan2_turns(5, 0, d as _, m), Some(2 * eighth));
                assert_eq!(dec_atan2_turns(0, -5, d as _, m), Some(4 * eighth));
            }
        }
    }

    /// Away from the eight directions: one column per mode, both signs,
    /// the four quadrants.
    #[test]
    fn turns_round_once_in_every_mode() {
        // 4836.02 and 11547.98 steps of 2^-16; 0.10241638..., and its
        // complements to a quarter and to half a turn.
        let fx: [(i32, i32, [i32; 6]); 3] = [
            (1, 2, [4836, 4837, 4836, 4836, 4836, 4836]),
            (2, 1, [11_547, 11_548, 11_547, 11_548, 11_548, 11_548]),
            (
                -2,
                1,
                [-11_548, -11_547, -11_547, -11_548, -11_548, -11_548],
            ),
        ];
        for (y, x, want) in fx {
            for (m, w) in MODES.into_iter().zip(want) {
                assert_eq!(fx_atan2_turns(y, x, 16, m), Some(w), "fx {y} {x} {m:?}");
                // The full kernel gives the same values there.
                assert_eq!(full(y, x, format(true, 16), true, m), Some(w));
            }
        }
        let dec: [(i32, i32, [i32; 6]); 5] = [
            (3, 4, [1024, 1025, 1024, 1024, 1024, 1024]),
            (-3, 4, [-1025, -1024, -1024, -1024, -1024, -1024]),
            (3, -4, [3975, 3976, 3975, 3976, 3976, 3976]),
            (4, 3, [1475, 1476, 1475, 1476, 1476, 1476]),
            (-4, -3, [-3525, -3524, -3524, -3524, -3524, -3524]),
        ];
        for (y, x, want) in dec {
            for (m, w) in MODES.into_iter().zip(want) {
                assert_eq!(dec_atan2_turns(y, x, 4, m), Some(w), "dec {y} {x} {m:?}");
                assert_eq!(full(y, x, format(false, 4), true, m), Some(w));
            }
        }
    }

    /// As `an_upper_end_in_turns_gets_two_units`, for the short kernel:
    /// 2 pi * 2^45 rounded down is one turn in units of 2^-45, less the
    /// roundings, below two units; the upper end is not below.
    #[test]
    fn a_short_upper_end_in_turns_gets_two_units() {
        let tau = ((1u128 << 64 | 0x921f_b544_42d1_8469) >> 17) as u64;
        let lower = in_turns_short(tau, false);
        assert!(lower <= 1 << 45 && lower > (1 << 45) - 2);
        assert_eq!(in_turns_short(tau, true), lower + 2);
        assert!(lower + 2 >= 1 << 45);
        assert_eq!(in_turns_short(0, false), 0);
        assert_eq!(in_turns_short(0, true), 2);
    }

    /// The points of the tests of the short kernel: the axes, the
    /// diagonals, the ends of the range, the ends of the intervals of the
    /// table with the largest coordinates, and random points.
    fn short_points() -> std::vec::Vec<(i32, i32)> {
        let mut pairs = std::vec![
            (1, 1),
            (0, 1),
            (0, -1),
            (1, 0),
            (-1, 0),
            (1, -1),
            (-1, -1),
            (1, i32::MAX),
            (i32::MAX, 1),
            (i32::MIN, i32::MIN),
            (i32::MIN, 1),
            (1, i32::MIN),
            (i32::MAX, i32::MIN),
            (i32::MAX, i32::MAX - 1),
            (1, 65_536),
            (2, 65_536),
            (511, 65_536),
            (65_536, 1),
            (-65_536, 3),
            (1, 128),
            (1, 127),
            (1, 129),
        ];
        for i in 0..64 {
            pairs.push((2 * i + 1, 128));
            pairs.push(((2 * i + 1) << 20, (128 << 20) + 1));
            pairs.push((((2 * i + 1) << 20) + 1, 128 << 20));
            pairs.push((i << 24, 1 << 30));
            pairs.push(((2 * i + 1) << 24, i32::MIN));
        }
        // Every size of the divisor of the quotient.
        for k in 0..31 {
            pairs.push((1 << k, 1 << k));
            pairs.push((1, 1 << k));
            pairs.push(((1 << k) / 3, 1 << k));
            pairs.push((((1 << k) / 3) | 1, (1 << k) | 1));
        }
        let mut s = 0x2545_f491_4f6c_dd1du64;
        for _ in 0..4_000 {
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            let (a, b) = (s as i32, (s >> 32) as i32);
            pairs.push((a, b));
            pairs.push((a >> (s % 31), b));
            pairs.push((a, b >> (s % 29)));
        }
        pairs
    }

    /// The smaller and the larger magnitude of a point, and whether they
    /// were exchanged.
    fn octant(y: i32, x: i32) -> (u64, u64, bool) {
        let (ay, ax) = (y.unsigned_abs() as u64, x.unsigned_abs() as u64);
        if ay > ax {
            (ax, ay, true)
        } else {
            (ay, ax, false)
        }
    }

    /// The quotient of the short kernel is the one of the 128-bit
    /// division.
    #[test]
    fn quotient_short_is_the_quotient() {
        // By hand: a zero dividend with the smallest and the largest
        // divisor, two exact quotients (for a power of two the reciprocal
        // is 2^34 - 1, one below the true one, and the first two steps
        // are one unit short), and floor(5 * 2^64 / 643).
        assert_eq!(quotient_short(0, 64), 0);
        assert_eq!(quotient_short(0, 1 << 38), 0);
        assert_eq!(quotient_short(3, 1 << 20), 3 << 44);
        assert_eq!(quotient_short(1 << 30, 1 << 37), 1 << 57);
        assert_eq!(quotient_short(5, 643), 143_442_799_951_085_160);
        for (y, x) in short_points() {
            let (lo, hi, _) = octant(y, x);
            if hi == 0 {
                continue;
            }
            let i = (quotient7(lo, hi) + 1) >> 1;
            let (n, dn) = ((lo << 6).abs_diff(i * hi), (hi << 6) + i * lo);
            let want = (((n as u128) << 64) / dn as u128) as u64;
            assert_eq!(quotient_short(n, dn), want, "{n} / {dn}");
        }
    }

    /// The series of the short kernel against the reference, in 1024ths
    /// of a unit of 2^-45: derived within 1.2 units.
    #[test]
    fn series_short_is_within_its_derived_bound() {
        // By hand: zero, and 2^-20, whose correction 2^-60 / 3 is below a
        // unit.
        assert_eq!(series_short(0), 0);
        assert_eq!(series_short(1 << 44), 1 << 25);
        let mut worst = 0u128;
        let mut check = |u: u64| {
            let want = atan_ratio(u >> 7, 1 << 57);
            let got = Big::from_u64(series_short(u)).shl(FRAC - 45);
            let err = got.abs_diff(&want).shr(FRAC - 55).low_u128();
            assert!(err <= 1_229, "{u:#x}: {err}");
            worst = worst.max(err);
        };
        for k in 0..=128u64 {
            check(k << 50);
            check((k << 50).saturating_sub(128));
        }
        let mut s = 0x9e37_79b9_7f4a_7c15u64;
        for _ in 0..4_000 {
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            check((s >> 7) & !127);
            check((s >> (7 + s % 30)) & !127);
        }
        // Recorded in the book.
        assert!(worst > SERIES_WORST.0 && worst < SERIES_WORST.1, "{worst}");
    }
    const SERIES_WORST: (u128, u128) = (990, 1_060);

    /// The error of the angle of the short kernel, in 1024ths of a unit of
    /// 2^-45 of a radian.
    fn short_error(y: i32, x: i32) -> u128 {
        let (lo, hi, swap) = octant(y, x);
        let (twice, u) = rotation_short(lo, hi);
        let got = Big::from_u64(angle_short(twice, u, swap, x < 0)).shl(FRAC - 45);
        let (_, want) = atan2_ref(y as i64, x as i64, 1);
        got.abs_diff(&want).shr(FRAC - 55).low_u128()
    }

    /// The angle of the short kernel is within the bound derived in
    /// docs/math/atan.md, 4.3 units, which the allowance of six covers.
    #[test]
    fn short_kernel_is_within_its_derived_bound() {
        let mut worst = 0u128;
        for (y, x) in short_points() {
            if y != 0 || x != 0 {
                let err = short_error(y, x);
                assert!(err <= 4_404, "{y} {x}: {err}");
                worst = worst.max(err);
            }
        }
        assert!((SHORT_ERR as u128) << 10 > 4_404);
        // Recorded in the book.
        assert!(worst > SHORT_WORST.0 && worst < SHORT_WORST.1, "{worst}");
    }
    const SHORT_WORST: (u128, u128) = (2_050, 2_200);

    /// The angle beside zero, in 1024ths of a unit of 2^-59 of a radian:
    /// derived within 1.06 units, and never above the quotient.
    #[test]
    fn beside_zero_is_within_its_derived_bound() {
        // By hand: 2^-20, whose correction is 2^-60 / 3, below a unit; and
        // 2^-14, whose correction is 2^-42 / 3 = 43 690.67 units of 2^-59.
        assert_eq!(beside_zero(1 << 44), 1 << 39);
        assert_eq!(beside_zero(1 << 50), (1 << 45) - 43_690);
        let mut worst = 0u128;
        let mut check = |u: u64| {
            let want = atan_ratio(u >> 7, 1 << 57);
            let got = Big::from_u64(beside_zero(u)).shl(FRAC - 59);
            let err = got.abs_diff(&want).shr(FRAC - 69).low_u128();
            assert!(err <= 1_086, "{u:#x}: {err}");
            assert!(beside_zero(u) <= u >> 5, "{u:#x}");
            worst = worst.max(err);
        };
        check((1 << SHORT_TINY) - 128);
        check(0);
        let mut s = 0x9e37_79b9_7f4a_7c15u64;
        for _ in 0..4_000 {
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            check((s >> 13) & !127);
            check((s >> (13 + s % 25)) & !127);
        }
        assert!((TINY_ERR as u128) << 10 > 1_086);
        // Recorded in the book.
        assert!(worst > TINY_WORST.0 && worst < TINY_WORST.1, "{worst}");
    }
    const TINY_WORST: (u128, u128) = (990, 1_060);

    /// In the formats of the short kernel, a quotient that is a whole
    /// number of steps, within 1/128 of the positive `x` axis, gives that
    /// number, or one less in a mode that rounds the magnitude down:
    /// whatever the size of the coordinates.
    #[test]
    fn short_kernel_keeps_a_whole_quotient_beside_zero() {
        let formats = [
            (true, 16),
            (true, 15),
            (true, 14),
            (true, 13),
            (true, 12),
            (true, 10),
            (true, 8),
            (false, 4),
            (false, 3),
        ];
        for (fx, n) in formats {
            let scale = format(fx, n);
            let one = scale.value as i32;
            for k in 1..(one / 128).min(600) {
                for by in [1, 7, 1_000, i32::MAX / one] {
                    if k.checked_mul(by).is_none() || by == 0 {
                        continue;
                    }
                    let (y, x) = (k * by, one * by);
                    for (mode, w) in MODES.into_iter().zip([k - 1, k, k - 1, k, k, k]) {
                        assert_eq!(atan2(y, x, scale, mode), Some(w), "{fx} {n} {k} {by}");
                    }
                    for (mode, w) in MODES.into_iter().zip([-k, 1 - k, 1 - k, -k, -k, -k]) {
                        assert_eq!(atan2(-y, x, scale, mode), Some(w), "{fx} {n} -{k} {by}");
                    }
                }
            }
        }
    }

    /// Beside zero the short kernel is far more precise than a step of
    /// 2^-45: a quotient just above a whole number, by more than its
    /// correction, is told from that number.
    #[test]
    fn short_kernel_tells_a_quotient_just_above_a_whole_number() {
        // Fx32<16>: y / x = 4 / (65536 - 2^-13), 4 steps and 7.45e-9; the
        // correction is 4^3 / (3 * 2^32) = 4.97e-9 step.
        let scale = format(true, 16);
        for (mode, w) in MODES.into_iter().zip([4, 5, 4, 4, 4, 4]) {
            assert_eq!(atan2(1 << 16, (1 << 30) - 2, scale, mode), Some(w));
        }
        // Dec32<4>: y / x = 1 / (10^4 - 10^-4), one step and 1.0e-8; the
        // correction is 1 / (3 * 10^8) = 3.3e-9 step.
        let scale = format(false, 4);
        for (mode, w) in MODES.into_iter().zip([1, 2, 1, 1, 1, 1]) {
            assert_eq!(atan2(100_000, 999_999_990, scale, mode), Some(w));
        }
        // One raw step over the largest abscissa: 2^-15 step in Fx32<16>,
        // far below the allowance of the other path.
        let scale = format(true, 16);
        for (mode, w) in MODES.into_iter().zip([0, 1, 0, 0, 0, 0]) {
            assert_eq!(atan2(1, i32::MAX, scale, mode), Some(w));
        }
    }

    /// The full kernel on the arguments of `atan2`, whatever the scale.
    fn full(y: i32, x: i32, scale: Scale, turns: bool, mode: Rounding) -> Option<i32> {
        let (ay, ax) = (y.unsigned_abs() as u64, x.unsigned_abs() as u64);
        let swap = ay > ax;
        let (lo, hi) = if swap { (ax, ay) } else { (ay, ax) };
        let (low, high) = angle(lo, hi, swap, x < 0, scale);
        if !turns {
            return rounded(y < 0, low, high, mode);
        }
        let (value, mode) = picked(y < 0, low, high, mode);
        finish(y < 0, in_turns(value, matches!(mode, Rounding::Ceil)), mode)
    }

    /// A point with its results in the six modes, in radians or in turns.
    type Point = (i32, i32, bool, [i32; 6]);

    /// Points whose true result is within the allowance of the short
    /// kernel of a rounding boundary, found by comparing the two kernels
    /// on random points: a directed mode returns the next value outward,
    /// or a nearest mode the other neighbour, where the full kernel does
    /// not. The first of each list is the one of the test of the
    /// threshold.
    const FX_OUTWARD: [Point; 6] = [
        // 12892 and a little: `Floor` gives 12891.
        (
            371_638_127,
            1_864_776_330,
            false,
            [12_891, 12_893, 12_891, 12_892, 12_892, 12_892],
        ),
        // A little below 80803: `Ceil` gives 80804.
        (
            517_816_073,
            181_913_391,
            false,
            [80_802, 80_804, 80_802, 80_803, 80_803, 80_803],
        ),
        // A magnitude a little below 153791, negative: `Floor` gives
        // -153792.
        (
            -1_679_695_436,
            -1_647_981_510,
            false,
            [-153_792, -153_790, -153_790, -153_791, -153_791, -153_791],
        ),
        // A magnitude beside 69968.5, which the short kernel computes as
        // that value itself: the tie rule then decides, on the magnitude,
        // and either neighbour is within the bound.
        (
            -1_486_089_832,
            817_966_079,
            false,
            [-69_969, -69_968, -69_968, -69_969, -69_968, -69_969],
        ),
        // In turns: a little below 9739, and 4134 and a little.
        (
            1_390_610_342,
            1_029_075_470,
            true,
            [9_738, 9_740, 9_738, 9_739, 9_739, 9_739],
        ),
        (
            850_250_176,
            2_031_717_858,
            true,
            [4_133, 4_135, 4_133, 4_134, 4_134, 4_134],
        ),
    ];
    const DEC_OUTWARD: [Point; 4] = [
        (
            1_074_810_920,
            1_242_651_753,
            false,
            [7_130, 7_132, 7_130, 7_131, 7_131, 7_131],
        ),
        (
            1_196_786_554,
            519_586_510,
            false,
            [11_611, 11_613, 11_611, 11_612, 11_612, 11_612],
        ),
        (
            569_819_297,
            1_132_368_675,
            true,
            [741, 743, 741, 742, 742, 742],
        ),
        (
            66_009_922,
            108_789_547,
            true,
            [867, 869, 867, 868, 868, 868],
        ),
    ];

    /// The entry of a format, in radians or in turns.
    fn entry(fx: bool, n: u32, y: i32, x: i32, turns: bool, mode: Rounding) -> Option<i32> {
        match (fx, turns) {
            (true, false) => fx_atan2(y, x, n, mode),
            (true, true) => fx_atan2_turns(y, x, n, mode),
            (false, false) => dec_atan2(y, x, n as usize, mode),
            (false, true) => dec_atan2_turns(y, x, n as usize, mode),
        }
    }

    #[test]
    fn short_kernel_steps_outward_beside_a_boundary() {
        for (fx, n, points) in [(true, 16, &FX_OUTWARD[..]), (false, 4, &DEC_OUTWARD[..])] {
            for &(y, x, turns, want) in points {
                let mut moved = 0;
                for (mode, w) in MODES.into_iter().zip(want) {
                    let got = entry(fx, n, y, x, turns, mode);
                    assert_eq!(got, Some(w), "{fx} {y} {x} {turns} {mode:?}");
                    moved += (full(y, x, format(fx, n), turns, mode) != got) as u32;
                }
                assert!(moved > 0, "{fx} {y} {x} {turns}");
            }
        }
    }

    /// The short kernel serves `Fx32<16>` and `Dec32<4>`, in radians and in
    /// turns: at a point where the two kernels differ, the entry gives the
    /// value of the short one. One format above, it gives the value of the
    /// full one.
    #[test]
    fn short_kernel_is_for_the_small_scales() {
        assert!(format(true, 16).value == SHORT_SCALE && format(false, 4).value < SHORT_SCALE);
        assert!(format(true, 17).value > SHORT_SCALE && format(false, 5).value > SHORT_SCALE);
        for (fx, n, points) in [(true, 16, &FX_OUTWARD[..]), (false, 4, &DEC_OUTWARD[..])] {
            for turns in [false, true] {
                let found = points.iter().find(|p| p.2 == turns);
                assert!(found.is_some(), "{fx} {turns}");
                let Some(&(y, x, _, want)) = found else {
                    continue;
                };
                // The first point of each kind differs under `Floor` or
                // under `Ceil`.
                let mut differ = 0;
                for (mode, w) in MODES.into_iter().zip(want).take(2) {
                    assert_eq!(entry(fx, n, y, x, turns, mode), Some(w));
                    differ += (full(y, x, format(fx, n), turns, mode) != Some(w)) as u32;
                    let above = entry(fx, n + 1, y, x, turns, mode);
                    assert_eq!(above, full(y, x, format(fx, n + 1), turns, mode));
                }
                assert_eq!(differ, 1, "{fx} {turns}");
            }
        }
    }
}
