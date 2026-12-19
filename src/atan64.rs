//! The arctangent of a quotient on 64 bits: the quotient of the two
//! arguments, brought to the first octant, is taken on 128 bits; it is
//! rotated by a tabulated angle to within 1/128, without a division, and
//! the rest is a short series. See `docs/math/wide-atan.md` for the
//! derivation of the bound.

use crate::Rounding;
use crate::atan::eighths;
use crate::convert::{Reciprocal, at};
use crate::int128::{fit_i64, shr_round_wide};
use crate::trig::{poly, sat_sub};
use crate::wide::U128;

const fn w(hi: u64, lo: u64) -> U128 {
    U128 { hi, lo }
}

const ZERO: U128 = w(0, 0);

/// `atan(i / 64) * 2^128`, rounded, for `i` in `0..=64`.
const ATAN_TABLE: [U128; 65] = [
    w(0x0000000000000000, 0x0000000000000000),
    w(0x03ffeaab776e5356, 0xef9e31590057dd81),
    w(0x07ff556eea5d892a, 0x13bcebbb6ed46311),
    w(0x0bfdc0c2186d14fc, 0xf220e10d61df56ec),
    w(0x0ffaaddb967ef4e3, 0x6cb2792dc0e2e0d5),
    w(0x13f59f0e7c559d6b, 0x1338a177e11cd9bf),
    w(0x17ee182602f10e8c, 0x126acfcf099f06cf),
    w(0x1be39ebe6f07c37d, 0xee3ca681661cbb3e),
    w(0x1fd5ba9aac2f6dc6, 0x5912f313e7d111df),
    w(0x23c3f5f6086e4dc9, 0x6f4dd64a60e82be6),
    w(0x27adddd18cc4d8b0, 0xd1d8674940d83fa1),
    w(0x2b93023c7d84d3be, 0xad534ffbc30b7a65),
    w(0x2f72f6979cb6044d, 0x1ec2d3e207271d22),
    w(0x334d51d2d90c4c39, 0xec03cf68691bbacf),
    w(0x3721aea524c14408, 0xbd88697072d54bc1),
    w(0x3aefabbe40ae6ce3, 0x2468a9a2cbef5e3a),
    w(0x3eb6ebf25901bac5, 0x5b71e7bd7de885f9),
    w(0x4277165f618d8962, 0xe47390cb8655e9d1),
    w(0x462fd68c2fc5e098, 0x6523a458dfc414c7),
    w(0x49e0dc815fbd16f8, 0x8322c92037f0a23d),
    w(0x4d89dcdc1faf2f34, 0xe2d5da4c693d7994),
    w(0x512a90db0abc26a2, 0xa1bc3aa4c45c6cf2),
    w(0x54c2b6654735276d, 0x4cdbfbbdfbecf461),
    w(0x5852100c273f8658, 0xda8ea8ee100507e1),
    w(0x5bd86507937bc239, 0xc55190916e7f2242),
    w(0x5f55812d8ecfdd69, 0xc885c2b249a08813),
    w(0x62c934e5286c95b6, 0xd0ba3748fa85146f),
    w(0x6633551535ac619e, 0x6c988fd0a76cdbe2),
    w(0x6993bb0f308ff2db, 0x213e4af4800f389b),
    w(0x6cea44769971b1ae, 0x187b1ca504031a2f),
    w(0x7036d3253b27be33, 0xe318f6cb3cc65c02),
    w(0x73794d0cb04d425d, 0x305bbe70e536e164),
    w(0x76b19c1586ed3da2, 0xb7f222f65e1d4682),
    w(0x79dfadfc5d68d10e, 0x53dc1bf34356f9fd),
    w(0x7d03742d50505f2e, 0x33691e3eaee47661),
    w(0x801ce39e0d205c99, 0xa6d6c6c54d938596),
    w(0x832bf4a6d9867e2a, 0x4b6a09cb61a515c1),
    w(0x8630a2dada1ed065, 0xd3e84ed5013ca37e),
    w(0x892aecdfde9547b5, 0x094478fc472b4afc),
    w(0x8c1ad445f3e09b8c, 0x439d801860205921),
    w(0x8f005d5ef7f59f9b, 0x5c835e1665c43748),
    w(0x91db8f1664f350e2, 0x10e4f9c1126e0220),
    w(0x94ac72c9847186f6, 0x18c4f393f78a32f9),
    w(0x97731420365e538b, 0xabd3fe19f1aeb6b3),
    w(0x9a2f80e671bdda20, 0x4226f8e2204ff3bd),
    w(0x9ce1c8e6a0b8cdb9, 0xf799c4e8174cf11c),
    w(0x9f89fdc4f4b7a1ec, 0xf8b492644f0701e0),
    w(0xa22832dbcadaae08, 0x92fe9c08637af0e6),
    w(0xa4bc7d1934f70924, 0x19a87f2a457dac9f),
    w(0xa746f2ddb7602294, 0x67b7d66f2d74e019),
    w(0xa9c7abdc4830f5c8, 0x916a84b5be7933f6),
    w(0xac3ec0fb997dd6a1, 0xa36273a56afa8ef4),
    w(0xaeac4c38b4d8c080, 0x14725e2f3e52070a),
    w(0xb110688aebdc6f6a, 0x43d65788b9f6a7b5),
    w(0xb36b31c91f043691, 0x590141744462f93a),
    w(0xb5bcc49059ecc4af, 0xf8f3cee75e3907d5),
    w(0xb8053e2bc2319e73, 0xcb2da55210a4443d),
    w(0xba44bc7dd470782f, 0x654c2cb10942e386),
    w(0xbc7b5deae98af280, 0xd4113006e80fb290),
    w(0xbea94144fd049aac, 0x1043c5e755282e7d),
    w(0xc0ce85b8ac526640, 0x89dd62c46e92fa25),
    w(0xc2eb4abb661628b5, 0xb373fe45c61bb9fb),
    w(0xc4ffaffabf8fbd54, 0x8cb43d10bc9e0221),
    w(0xc70bd54ce602ee13, 0xe7d54fbd09f2be38),
    w(0xc90fdaa22168c234, 0xc4c6628b80dc1cd1),
];
/// `2^128 / (1 + (i / 64)^2)`, rounded, for `i` in `1..=64`.
const INV_NORM: [U128; 64] = [
    w(0xfff000fff000fff0, 0x00fff000fff00100),
    w(0xffc00ffc00ffc00f, 0xfc00ffc00ffc0100),
    w(0xff7050d289929d87, 0x63d7d6974ae5deb3),
    w(0xff00ff00ff00ff00, 0xff00ff00ff00ff01),
    w(0xfe726d355c9f4720, 0xdca73ab446521fae),
    w(0xfdc504b567d65dad, 0x3a3cf6d4a1947200),
    w(0xfcf9449ddc8c9182, 0x60b7cd1bdab23e22),
    w(0xfc0fc0fc0fc0fc0f, 0xc0fc0fc0fc0fc0fc),
    w(0xfb0921c50a7af198, 0xe9e001f612438a15),
    w(0xf9e621ad8389e23a, 0x14fcd3d4128c1480),
    w(0xf8a78ce671475490, 0x7b5b1ee6523262f4),
    w(0xf74e3fc22c700f74, 0xe3fc22c700f74e40),
    w(0xf5db25464996b808, 0x29c6bcd571811c45),
    w(0xf44f35ae678b9240, 0x6ae2a77c4d4d0ffc),
    w(0xf2ab74e436be2d9e, 0x7b5966ca80536af0),
    w(0xf0f0f0f0f0f0f0f0, 0xf0f0f0f0f0f0f0f1),
    w(0xef20c06c5ad73119, 0x29823f66cf04ba96),
    w(0xed3c00ed3c00ed3c, 0x00ed3c00ed3c00ed),
    w(0xeb43d57efeadce7d, 0x1971e6272c2b6c45),
    w(0xe939651fe2d8d35c, 0x03a4e5947f8b634d),
    w(0xe71dd94ae03b95b2, 0x054dcf5c97e55e0f),
    w(0xe4f25c8ffc6c368d, 0xc00e4f25c8ffc6c3),
    w(0xe2b8193d7ecf589e, 0x155d9960eb934a3a),
    w(0xe070381c0e070381, 0xc0e070381c0e0704),
    w(0xde1bdf3f63d46707, 0x6dcea78ec6cab230),
    w(0xdbbc30ece6e4bf68, 0xee9e5d2142bc67dc),
    w(0xd9524a991f5b4fa3, 0x77f63ccda61f1766),
    w(0xd6df43fca482f00d, 0x6df43fca482f00d7),
    w(0xd4642e40d1129d87, 0xcdce5311ae9719c5),
    w(0xd1e2134440c4c3f2, 0x0ffcb877b2eefced),
    w(0xcf59f4f6d6565cd7, 0xa74f05b86b520f4a),
    w(0xcccccccccccccccc, 0xcccccccccccccccd),
    w(0xca3b8b48225d1e2a, 0xc1d6d2a043f000ca),
    w(0xc7a717977e89a6b3, 0xc3f2bde76ef098dc),
    w(0xc5104f498fe698e5, 0xc78473464a6147ed),
    w(0xc2780613c0309e01, 0x84f00c2780613c03),
    w(0xbfdf05ab069add61, 0xf32a34beef2ee3f1),
    w(0xbd460dad8ffd0ae7, 0xc949c00bd460dad9),
    w(0xbaadd39bea4e4ca8, 0xa1856697673abf54),
    w(0xb81702e05c0b8170, 0x2e05c0b81702e05c),
    w(0xb5823ce3102cab0c, 0xfbe0fafe1831fc5e),
    w(0xb2f01929c389df7f, 0x636de9fb74e75c71),
    w(0xb0612581a869c23f, 0xfd3e7b69f95e58f7),
    w(0xadd5e6323fd48a86, 0x73700add5e6323fd),
    w(0xab4ed637f5a0ba07, 0x9ca0c4bc8a044417),
    w(0xa8cc67855b7cc91b, 0x8755e1ffab99cc3d),
    w(0xa64f0349f000a64f, 0x0349f000a64f034a),
    w(0xa3d70a3d70a3d70a, 0x3d70a3d70a3d70a4),
    w(0xa164d4eec7ee0846, 0x4b6abe00142c9a9e),
    w(0x9ef8b415bc009ef8, 0xb415bc009ef8b416),
    w(0x9c92f0e69464c390, 0x8863ffd8db43c65b),
    w(0x9a33cd67009a33cd, 0x67009a33cd67009a),
    w(0x97db84c39b0242f4, 0xea29bef89f45bcbf),
    w(0x958a4ba5754432d1, 0xffb53ada2d455de7),
    w(0x934050872c09ec15, 0x6d1bb7ab28719a1e),
    w(0x90fdbc090fdbc090, 0xfdbc090fdbc090fe),
    w(0x8ec2b143ffdc4f53, 0xaf0008ec2b143ffe),
    w(0x8c8f4e1aa1264c0b, 0x87c1682f38243cf2),
    w(0x8a63ab88aa8dd5e6, 0xee31cd1e1a8e604b),
    w(0x883fddf00883fddf, 0x00883fddf00883fe),
    w(0x8623f563a7d6ddf9, 0x40f1089cef119617),
    w(0x840ffdefc00840ff, 0xdefc00840ffdefc0),
    w(0x8203ffdf7f000820, 0x3ffdf7f000820400),
    w(0x8000000000000000, 0x0000000000000000),
];
/// `2^128 / (2k + 3)`, rounded, for `k` in `0..=2`: the first coefficients
/// of `(1 - atan(u) / u) / u^2` in `u^2`, with alternating signs.
const ATAN_HEAD: [U128; 3] = [
    w(0x5555555555555555, 0x5555555555555555),
    w(0x3333333333333333, 0x3333333333333333),
    w(0x2492492492492492, 0x4924924924924925),
];
/// `2^67 / (2k + 3)`, rounded, for `k` in `3..=7`.
const ATAN_TAIL: [u64; 5] = [
    0xe38e38e38e38e38e,
    0xba2e8ba2e8ba2e8c,
    0x9d89d89d89d89d8a,
    0x8888888888888889,
    0x7878787878787878,
];
/// The tail is in units of 2^-67 and fills the high limb, which counts in
/// units of 2^-64: the shift that brings it to 2^-128.
const TAIL_SHIFT: u32 = 3;
/// `1 / (2 pi) * 2^130`, rounded down.
const INV_TAU: U128 = w(0xa2f9836e4e441529, 0xfc2757d1f534ddc0);
/// `pi / 2 * 2^126`, rounded down.
const HALF_PI: U128 = w(0x6487ed5110b4611a, 0x62633145c06e0e68);

/// The weight of the allowance: the angle is known to 2^-122 radian, that
/// is `scale >> ERR_SHIFT` units of 2^-62 of a step.
const ERR_SHIFT: u32 = 60;

/// `(floor(n / h), n mod h)`, with `by` the reciprocal of `h`.
///
/// Under the model checker the division is the plain one
/// ([`div_rem_plain`]), as for
/// [`div_round_wide_run`](crate::convert::div_round_wide_run).
#[inline]
const fn div_rem(n: u128, h: u64, by: Reciprocal) -> (u128, u64) {
    #[cfg(kani)]
    {
        let _ = by;
        div_rem_plain(n, h)
    }
    #[cfg(not(kani))]
    {
        let _ = h;
        by.div_rem_wide(n)
    }
}

/// `(floor(n / d), n mod d)` by the division of the language, and zeros for
/// `d = 0`: what the model checker reads in place of the reciprocal, and
/// what the tests compare the reciprocal with.
#[cfg(any(test, kani))]
const fn div_rem_plain(n: u128, d: u64) -> (u128, u64) {
    match (n.checked_div(d as u128), n.checked_rem(d as u128)) {
        #[expect(
            clippy::cast_possible_truncation,
            reason = "a remainder is below its divisor, a u64"
        )]
        (Some(q), Some(r)) => (q, r as u64),
        _ => (0, 0),
    }
}

/// `l / h` in units of 2^-128, rounded down, for `l <= h`; the largest
/// value for `l = h`.
#[expect(
    clippy::cast_possible_truncation,
    reason = "l < h, and a remainder is below h: each quotient is below 2^64"
)]
const fn ratio(l: u64, h: u64, by: Reciprocal) -> U128 {
    if l >= h {
        return w(u64::MAX, u64::MAX);
    }
    let (q1, r1) = div_rem((l as u128) << 64, h, by);
    let (q0, _) = div_rem((r1 as u128) << 64, h, by);
    w(q1 as u64, q0 as u64)
}

/// `scale * l / h` in units of 2^-62 of a step, rounded up, for `l <= h`
/// and `scale <= 2^62`.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "scale * l is below 2^126; the quotient is at most the scale, 2^62, and the second one below 2^62: the sum is below 2^125"
)]
const fn quotient_up(l: u64, h: u64, scale: u64, by: Reciprocal) -> U128 {
    let (q0, r0) = div_rem(scale as u128 * l as u128, h, by);
    let (q1, r1) = div_rem((r0 as u128) << 62, h, by);
    let q = (q0 << 62) + q1 + (r1 != 0) as u128;
    #[expect(
        clippy::cast_possible_truncation,
        reason = "the two limbs of a 128-bit value"
    )]
    w((q >> 64) as u64, q as u64)
}

/// `x + x * y` or `x - x * y`, for `y` in units of 2^-128.
const fn scaled(x: U128, y: U128, minus: bool) -> U128 {
    if minus {
        x.sub(x.mul_high(y))
    } else {
        x.add(x.mul_high(y))
    }
}

/// `atan(u)` in units of 2^-128, for `u` in units of 2^-128, at most
/// `2^121 + 2^107` (a hair above 1/128). The early return is unreachable:
/// every index is in range.
#[expect(clippy::arithmetic_side_effects, reason = "n > 0 in the loop")]
pub(crate) const fn small(u: U128) -> U128 {
    // atan(u) = u (1 - z P(z)) with z = u^2: the terms of P from the
    // fourth are below 2^-44 together, and their factor is computed on 64
    // bits.
    let z = u.mul_high(u);
    let mut h = w(poly(&ATAN_TAIL, z.hi), 0).shr(TAIL_SHIFT);
    let mut n = ATAN_HEAD.len();
    while n > 0 {
        n -= 1;
        let Some(c) = at(&ATAN_HEAD, n) else {
            return ZERO;
        };
        // The coefficients decrease and z is below one: the product is
        // below the previous coefficient, itself below this one.
        h = c.sub(z.mul_high(h));
    }
    scaled(u, z.mul_high(h), true)
}

/// `atan(t)` in units of 2^-128, for `t` in units of 2^-128 (below one):
/// within 21 units of the true value. The early returns are unreachable:
/// every index is in range.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "twice is below 128, so i is at most 64; i >= 1 where one is subtracted; v is below 2^121 and e below 2^120"
)]
pub(crate) const fn first_octant(t: U128) -> U128 {
    // i = round(64 t), and d = t - i / 64, at most 1/128 in magnitude,
    // negative when the doubled quotient is odd. For i = 64 the high limb
    // of i / 64 wraps to zero, as the subtraction needs.
    let twice = t.hi >> 57;
    let i = (twice + 1) >> 1;
    let c = w(i << 58, 0);
    let negative = twice & 1 == 1;
    let d = if negative { c.sub(t) } else { t.sub(c) };
    if i == 0 {
        return small(d);
    }
    let (Some(k), Some(angle)) = (at(&INV_NORM, i as usize - 1), at(&ATAN_TABLE, i as usize))
    else {
        return ZERO;
    };
    // The rest of the rotation by atan(i / 64) has the tangent
    // u = d / (1 + c t) = v / (1 + e), with c = i / 64, v = d / (1 + c^2)
    // and e = c v, at most 2^-8 in magnitude and of the sign of d.
    let v = d.mul_high(k);
    let e = w(v.hi * i, 0).add(U128::mul(v.lo, i)).shr(6);
    // 1 / (1 + e) = (1 - e)(1 + e^2)(1 + e^4)(1 + e^8), to 2^-128.
    let e2 = e.mul_high(e);
    let e4 = e2.mul_high(e2);
    let e8 = e4.mul_high(e4);
    let u = scaled(v, e, !negative);
    let u = scaled(u, e2, false);
    let u = scaled(u, e4, false);
    let u = scaled(u, e8, false);
    let rest = small(u);
    if negative {
        angle.sub(rest)
    } else {
        angle.add(rest)
    }
}

/// The angle of the point `(hi, lo)` moved to its octant, in units of
/// 2^-126 radian: `t` is `lo / hi` as [`ratio`] gives it. With `swap` the
/// point is `(lo, hi)`; with `flip` its abscissa is negative. Within 9
/// units of the true value.
pub(crate) const fn angle(t: U128, swap: bool, flip: bool) -> U128 {
    let phi = first_octant(t).shr(2);
    // The octant: the angle itself, pi/2 minus it, pi/2 plus it, or pi
    // minus it.
    let base = match (flip, swap) {
        (false, false) => ZERO,
        (true, false) => HALF_PI.shl(1),
        _ => HALF_PI,
    };
    if flip ^ swap {
        base.sub(phi)
    } else {
        base.add(phi)
    }
}

/// `scale * atan2(lo, hi)`, the angle of the point `(hi, lo)` moved to its
/// octant, in units of 2^-62 of a step: a lower end, a best value and an
/// upper end. `lo <= hi`, `hi` in `1..=2^63` with `by` its reciprocal, and
/// `scale <= 2^62`; `swap` and `flip` as for [`angle`].
#[expect(
    clippy::arithmetic_side_effects,
    reason = "the angle is at most pi * 2^126 and scale <= 2^62 by the precondition: the product is below 2^126, and the allowance at most 6"
)]
pub(crate) const fn interval(
    lo: u64,
    hi: u64,
    swap: bool,
    flip: bool,
    scale: u64,
    by: Reciprocal,
) -> (U128, U128, U128) {
    let a = angle(ratio(lo, hi, by), swap, flip);
    // The scale times the angle, less than one unit short.
    let best = U128::mul(scale, a.hi).add(w(0, U128::mul(scale, a.lo).hi));
    let err = w(0, (scale >> ERR_SHIFT) + 2);
    let high = best.add(err);
    // In the first octant the angle is below its tangent, lo / hi.
    let high = if swap || flip {
        high
    } else {
        let cap = quotient_up(lo, hi, scale, by);
        if cap.lt(high) { cap } else { high }
    };
    (sat_sub(best, err), best, high)
}

/// `atan2(y, x)` in steps of the format: `None` for `y = x = 0` and when
/// the result does not fit. Precondition: `scale <= 2^62`.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "over <= ay, and ax + over is the larger magnitude, at most 2^63"
)]
const fn atan2(y: i64, x: i64, scale: u64, mode: Rounding) -> Option<i64> {
    let (ay, ax) = (y.unsigned_abs(), x.unsigned_abs());
    // The larger magnitude divides the smaller: `over` is what |y| has above
    // |x|, zero on the diagonal, which is computed without the swap.
    let over = ay.saturating_sub(ax);
    let (lo, hi) = (ay - over, ax + over);
    if y == 0 && x.is_positive() {
        return Some(0);
    }
    // No reciprocal of zero: the origin has no angle.
    let Some(by) = Reciprocal::of(hi) else {
        return None;
    };
    let (low, best, high) = interval(lo, hi, over != 0, x.is_negative(), scale, by);
    rounded(y.is_negative(), (low, best, high), mode)
}

/// An angle in steps of the format, from the interval of its magnitude in
/// units of 2^-62 of a step and its sign, rounded per `mode`: `None` when
/// it does not fit.
const fn rounded(
    negative: bool,
    (low, best, high): (U128, U128, U128),
    mode: Rounding,
) -> Option<i64> {
    // The magnitude, rounded the other way for a negative result.
    let mode = match (negative, mode) {
        (true, Rounding::Floor) => Rounding::Ceil,
        (true, Rounding::Ceil) => Rounding::Floor,
        (_, m) => m,
    };
    let picked = match mode {
        Rounding::Floor | Rounding::Trunc => low,
        Rounding::Ceil => high,
        // The tie rule is applied to the magnitude. No true result is a
        // tie.
        Rounding::NearestTiesAway | Rounding::NearestTiesEven | Rounding::NearestTiesUp => best,
    };
    // At most pi * 2^62 steps, on 64 bits.
    let r = picked.shr_round(62, mode).lo;
    if negative {
        0i64.checked_sub_unsigned(r)
    } else {
        0i64.checked_add_unsigned(r)
    }
}

/// `scale * atan2(lo, hi) / (2 pi)`, the angle in turns of the point `(hi,
/// lo)` moved to its octant, in units of 2^-62 of a step: a lower end, a
/// best value and an upper end, with the arguments of [`interval`]. The
/// point is on no axis and no diagonal: `0 < lo < hi`.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "the angle is at most half a turn, 2^125 units, and scale <= 2^62 by the precondition: the product is below 2^124, and the allowance at most 6; k is at most 3"
)]
pub(crate) const fn interval_turns(
    lo: u64,
    hi: u64,
    swap: bool,
    flip: bool,
    scale: u64,
    by: Reciprocal,
) -> (U128, U128, U128) {
    // The angle in units of 2^-126 turn: that in radians, within 9 units,
    // times a constant rounded down, is within 4 units.
    let a = angle(ratio(lo, hi, by), swap, flip)
        .mul_shr(INV_TAU, 127)
        .shr(3);
    // The scale times the angle, less than one unit short.
    let best = U128::mul(scale, a.hi).add(w(0, U128::mul(scale, a.lo).hi));
    let err = w(0, (scale >> ERR_SHIFT) + 2);
    // The point is strictly inside its octant, whose two ends are whole
    // eighths of a turn and exact: scale * k / 8, in units of 2^-62 of a
    // step. Beside an axis or a diagonal the angle can be closer to an end
    // than the allowance, for coordinates near 2^63: the interval stops at
    // the end, so that no result is beyond it.
    let k = match (flip, swap) {
        (false, false) => 0,
        (false, true) => 1,
        (true, true) => 2,
        (true, false) => 3,
    };
    let (floor, ceil) = (U128::mul(scale, k).shl(59), U128::mul(scale, k + 1).shl(59));
    (
        within(sat_sub(best, err), floor, ceil),
        within(best, floor, ceil),
        within(best.add(err), floor, ceil),
    )
}

/// `value` brought into `low..=high`.
const fn within(value: U128, low: U128, high: U128) -> U128 {
    if value.lt(low) {
        low
    } else if high.lt(value) {
        high
    } else {
        value
    }
}

/// `atan2(y, x)` in turns, in steps of the format: `None` for `y = x = 0`.
/// On an axis or a diagonal the result is a whole number of eighths of a
/// turn, rounded once. Precondition: `scale <= 2^62`.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "over <= ay, and ax + over is the larger magnitude, at most 2^63; k is at most 4 in magnitude and the scale at most 2^62, on 128 bits"
)]
const fn atan2_turns(y: i64, x: i64, scale: u64, mode: Rounding) -> Option<i64> {
    if let Some(k) = eighths(y, x) {
        // k / 8 turn, exactly: at most half the scale in magnitude.
        return fit_i64(shr_round_wide(k as i128 * scale as i128, 3, mode));
    }
    let (ay, ax) = (y.unsigned_abs(), x.unsigned_abs());
    let over = ay.saturating_sub(ax);
    let (lo, hi) = (ay - over, ax + over);
    // No reciprocal of zero: the origin has no angle.
    let Some(by) = Reciprocal::of(hi) else {
        return None;
    };
    let interval = interval_turns(lo, hi, over != 0, x.is_negative(), scale, by);
    rounded(y.is_negative(), interval, mode)
}

/// `atan2(y, x)` for two raw values of `Fx64<F>`, as a raw value of the
/// same format. `f` is the F of an Fx64, at most 62.
pub(crate) const fn fx_atan2(y: i64, x: i64, f: u32, mode: Rounding) -> Option<i64> {
    atan2(y, x, 1 << f, mode)
}

/// `atan2(y, x)` for two raw values of `Dec64<D>`.
pub(crate) const fn dec_atan2(y: i64, x: i64, d: u32, mode: Rounding) -> Option<i64> {
    match 10u64.checked_pow(d) {
        Some(scale) if d <= 18 => atan2(y, x, scale, mode),
        _ => None,
    }
}

/// `atan2(y, x)` in turns for two raw values of `Fx64<F>`, as a raw value
/// of the same format. `f` is the F of an Fx64, at most 62.
pub(crate) const fn fx_atan2_turns(y: i64, x: i64, f: u32, mode: Rounding) -> Option<i64> {
    atan2_turns(y, x, 1 << f, mode)
}

/// `atan2(y, x)` in turns for two raw values of `Dec64<D>`.
pub(crate) const fn dec_atan2_turns(y: i64, x: i64, d: u32, mode: Rounding) -> Option<i64> {
    match 10u64.checked_pow(d) {
        Some(scale) if d <= 18 => atan2_turns(y, x, scale, mode),
        _ => None,
    }
}

#[cfg(test)]
#[allow(
    clippy::indexing_slicing,
    reason = "test code: an index out of range fails the test"
)]
mod tests {
    use super::*;
    use crate::big::{Big, FRAC, atan_ratio_wide, atan2_ref_wide, pi, round_at};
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
        Big::from_u64(v.hi).shl(64).add(&Big::from_u64(v.lo))
    }

    fn narrow(v: U128) -> u128 {
        (v.hi as u128) << 64 | v.lo as u128
    }

    /// Every constant is the documented value, recomputed by the reference.
    #[test]
    fn tables_are_the_documented_values() {
        assert_eq!(ATAN_TABLE[0], ZERO);
        for i in 1..=64u64 {
            assert_eq!(
                narrow(ATAN_TABLE[i as usize]),
                round_at(&atan_ratio_wide(i, 64), 128),
                "atan {i}"
            );
            assert_eq!(
                narrow(INV_NORM[i as usize - 1]),
                round_at(&Big::real(4096).div_u64(4096 + i * i), 128),
                "norm {i}"
            );
        }
        for k in 0..8u64 {
            let c = Big::real(1).div_u64(2 * k + 3);
            if k < 3 {
                assert_eq!(narrow(ATAN_HEAD[k as usize]), round_at(&c, 128), "{k}");
            } else {
                assert_eq!(ATAN_TAIL[k as usize - 3] as u128, round_at(&c, 67), "{k}");
            }
        }
        assert_eq!(ATAN_TAIL.len(), 5);
        assert_eq!(64 + TAIL_SHIFT, 67);
        assert_eq!(narrow(HALF_PI), pi().shr(1 + FRAC - 126).low_u128());
    }

    fn next(x: &mut u64) -> u64 {
        *x ^= *x << 13;
        *x ^= *x >> 7;
        *x ^= *x << 17;
        *x
    }

    /// Pairs `l <= h`: the ends, the quotients beside each `i / 128`, where
    /// the table index and the sign of the rest change, and random ones.
    fn pairs() -> std::vec::Vec<(u64, u64)> {
        let mut out = std::vec![
            (0, 1),
            (1, 1),
            (0, 1 << 63),
            (1, 1 << 63),
            (1 << 63, 1 << 63),
            ((1 << 63) - 1, 1 << 63),
            (u64::MAX - 1, u64::MAX),
            (u64::MAX, u64::MAX),
            (1, u64::MAX),
            (1, 2),
            (1, 3),
            (2, 3),
            (3, 4),
            (1, 128),
            (1, 129),
            (1, 127),
        ];
        for h in [1u64 << 63, (1 << 62) + 12_345, 1_000_000_007, u64::MAX] {
            for i in 0..=128u64 {
                let l = ((h as u128 * i as u128) >> 7) as u64;
                for l in [l.saturating_sub(1), l, l.saturating_add(1).min(h)] {
                    out.push((l, h));
                }
            }
        }
        let mut x = 0x9e37_79b9_7f4a_7c15u64;
        for _ in 0..3_000 {
            let h = (next(&mut x) >> (next(&mut x) % 64)).max(1);
            let l = next(&mut x) % h;
            out.push((l, h));
            out.push((l >> (next(&mut x) % 64), h));
        }
        out
    }

    #[test]
    fn divisions_are_the_true_quotients() {
        assert_eq!(div_rem_plain(7, 0), (0, 0));
        assert_eq!(div_rem_plain(7, 2), (3, 1));
        let mut x = 0x2545_f491_4f6c_dd1du64;
        for (l, h) in pairs() {
            let by = Reciprocal::exact(h);
            // The plain division is the one the reciprocal computes.
            let n = (next(&mut x) as u128) << 64 | l as u128;
            assert_eq!(div_rem_plain(n, h), div_rem(n, h, by), "{n} / {h}");
            let n = Big::from_u64(l).shl(128);
            let q = n.div_u64(h);
            let want = if l == h { u128::MAX } else { q.low_u128() };
            assert_eq!(narrow(ratio(l, h, by)), want, "{l} / {h}");
            for scale in [1, 1 << 62, 1_000_000_000_000_000_000, next(&mut x) >> 2] {
                let n = Big::from_u64(scale).mul_u64(l).shl(62);
                let q = n.div_u64(h);
                let exact = q.mul_u64(h).cmp(&n) == Ordering::Equal;
                assert_eq!(
                    narrow(quotient_up(l, h, scale, by)),
                    q.low_u128() + !exact as u128,
                    "{scale} * {l} / {h}"
                );
            }
        }
    }

    #[test]
    fn scaled_adds_or_subtracts_the_product() {
        let x = w(1 << 60, 0);
        let quarter = w(1 << 62, 0);
        assert_eq!(scaled(x, quarter, false), w(5 << 58, 0));
        assert_eq!(scaled(x, quarter, true), w(3 << 58, 0));
        assert_eq!(scaled(x, ZERO, true), x);
        assert_eq!(scaled(ZERO, quarter, false), ZERO);
    }

    /// The four octants of the first two quadrants, as `angle` takes them,
    /// with a point of each for the reference.
    fn octants(l: u64, h: u64) -> [(bool, bool, i64, i64); 4] {
        // The reference takes two `i64`: the pair is halved when it does
        // not fit, which keeps the quotient only when both are even.
        let (y, x) = (l as i64, h as i64);
        [
            (false, false, y, x),
            (true, false, x, y),
            (true, true, x, -y),
            (false, true, y, -x),
        ]
    }

    #[test]
    fn kernel_is_within_its_derived_bound() {
        let (mut worst, mut worst_angle) = (0, 0);
        for (l, h) in pairs() {
            let t = ratio(l, h, Reciprocal::exact(h));
            // In units of 2^-128.
            let got = big(first_octant(t)).shl(FRAC - 128);
            let err = got
                .abs_diff(&atan_ratio_wide(l, h))
                .shr(FRAC - 128)
                .low_u128();
            // Derived in docs/math/wide-atan.md: below 21 units.
            assert!(err < 21, "atan({l} / {h}): {err}");
            worst = worst.max(err);
            if h >= 1 << 63 {
                continue;
            }
            for (swap, flip, y, x) in octants(l, h) {
                if (y, x) == (0, 0) {
                    continue;
                }
                // In units of 2^-126, to 1/16 of a unit.
                let got = big(angle(t, swap, flip)).shl(FRAC - 126);
                let (_, want) = atan2_ref_wide(y, x, 1);
                let err = got.abs_diff(&want).shr(FRAC - 130).low_u128();
                // Below 9 units.
                assert!(err < 9 * 16, "angle({y}, {x}): {err}");
                worst_angle = worst_angle.max(err);
            }
        }
        // Recorded in the book: 7 units of 2^-128 for the first octant, and
        // 2.9 units of 2^-126 for the angle (in sixteenths here).
        assert_eq!(worst, 7);
        assert!((40..=47).contains(&worst_angle), "{worst_angle}");
    }

    /// `(scale, f or d)` of the formats the tests go through.
    const SCALES: [u64; 8] = [
        1,
        1 << 20,
        1 << 32,
        1 << 61,
        1 << 62,
        1_000,
        1_000_000_000_000,
        1_000_000_000_000_000_000,
    ];

    #[test]
    fn interval_contains_the_true_value() {
        for (l, h) in pairs() {
            if h >= 1 << 63 {
                continue;
            }
            let by = Reciprocal::exact(h);
            for scale in SCALES {
                for (swap, flip, y, x) in octants(l, h) {
                    if (y, x) == (0, 0) {
                        continue;
                    }
                    let (low, best, high) = interval(l, h, swap, flip, scale, by);
                    let (_, want) = atan2_ref_wide(y, x, scale);
                    let what = std::format!("{scale} {y} {x}");
                    let at = |v: U128| big(v).shl(FRAC - 62);
                    // The axis itself is exact: both ends may equal it.
                    assert!(at(low).cmp(&want) != Ordering::Greater, "low {what}");
                    assert!(at(high).cmp(&want) != Ordering::Less, "high {what}");
                    assert!(!best.lt(low), "order {what}");
                    let width = high.sub(low);
                    assert!(
                        width.hi == 0 && width.lo <= 2 * ((scale >> ERR_SHIFT) + 2),
                        "width {what}"
                    );
                }
            }
        }
    }

    /// One column per mode: Floor, Ceil, Trunc, Away, Even, Up. The
    /// expected values are from an independent computation with 400 bits.
    #[test]
    fn rounds_once_in_every_mode() {
        type Rows<'a> = &'a [(i64, i64, [Option<i64>; 6])];
        // The points (1, 1), (-1, -1), (0, 1), (-1, 0), (4, 3), (4, -3)
        // and (-2, 1) as (x, y), then the ends of the range and two small
        // quotients. Fx64<32>: pi / 4 is 3373259426.15 steps.
        let fx32: Rows = &[
            (
                4_294_967_296,
                4_294_967_296,
                [
                    Some(3_373_259_426),
                    Some(3_373_259_427),
                    Some(3_373_259_426),
                    Some(3_373_259_426),
                    Some(3_373_259_426),
                    Some(3_373_259_426),
                ],
            ),
            (
                -4_294_967_296,
                -4_294_967_296,
                [
                    Some(-10_119_778_279),
                    Some(-10_119_778_278),
                    Some(-10_119_778_278),
                    Some(-10_119_778_278),
                    Some(-10_119_778_278),
                    Some(-10_119_778_278),
                ],
            ),
            (
                4_294_967_296,
                0,
                [
                    Some(6_746_518_852),
                    Some(6_746_518_853),
                    Some(6_746_518_852),
                    Some(6_746_518_852),
                    Some(6_746_518_852),
                    Some(6_746_518_852),
                ],
            ),
            (
                0,
                -4_294_967_296,
                [
                    Some(13_493_037_704),
                    Some(13_493_037_705),
                    Some(13_493_037_704),
                    Some(13_493_037_705),
                    Some(13_493_037_705),
                    Some(13_493_037_705),
                ],
            ),
            (
                12_884_901_888,
                17_179_869_184,
                [
                    Some(2_763_816_217),
                    Some(2_763_816_218),
                    Some(2_763_816_217),
                    Some(2_763_816_217),
                    Some(2_763_816_217),
                    Some(2_763_816_217),
                ],
            ),
            (
                -12_884_901_888,
                17_179_869_184,
                [
                    Some(-2_763_816_218),
                    Some(-2_763_816_217),
                    Some(-2_763_816_217),
                    Some(-2_763_816_217),
                    Some(-2_763_816_217),
                    Some(-2_763_816_217),
                ],
            ),
            (
                4_294_967_296,
                -8_589_934_592,
                [
                    Some(11_501_686_386),
                    Some(11_501_686_387),
                    Some(11_501_686_386),
                    Some(11_501_686_387),
                    Some(11_501_686_387),
                    Some(11_501_686_387),
                ],
            ),
            (
                9_223_372_036_854_775_807,
                1,
                [
                    Some(6_746_518_852),
                    Some(6_746_518_853),
                    Some(6_746_518_852),
                    Some(6_746_518_852),
                    Some(6_746_518_852),
                    Some(6_746_518_852),
                ],
            ),
            (
                1,
                9_223_372_036_854_775_807,
                [Some(0), Some(1), Some(0), Some(0), Some(0), Some(0)],
            ),
            (
                -9_223_372_036_854_775_808,
                -9_223_372_036_854_775_808,
                [
                    Some(-10_119_778_279),
                    Some(-10_119_778_278),
                    Some(-10_119_778_278),
                    Some(-10_119_778_278),
                    Some(-10_119_778_278),
                    Some(-10_119_778_278),
                ],
            ),
            (
                -9_223_372_036_854_775_808,
                9_223_372_036_854_775_807,
                [
                    Some(-3_373_259_427),
                    Some(-3_373_259_426),
                    Some(-3_373_259_426),
                    Some(-3_373_259_426),
                    Some(-3_373_259_426),
                    Some(-3_373_259_426),
                ],
            ),
            (
                9_223_372_036_854_775_807,
                -9_223_372_036_854_775_808,
                [
                    Some(10_119_778_278),
                    Some(10_119_778_279),
                    Some(10_119_778_278),
                    Some(10_119_778_278),
                    Some(10_119_778_278),
                    Some(10_119_778_278),
                ],
            ),
            (
                7,
                1_000,
                [
                    Some(30_064_280),
                    Some(30_064_281),
                    Some(30_064_280),
                    Some(30_064_280),
                    Some(30_064_280),
                    Some(30_064_280),
                ],
            ),
            (
                -1_000,
                7,
                [
                    Some(-6_716_454_573),
                    Some(-6_716_454_572),
                    Some(-6_716_454_572),
                    Some(-6_716_454_572),
                    Some(-6_716_454_572),
                    Some(-6_716_454_572),
                ],
            ),
        ];
        let dec12: Rows = &[
            (
                1_000_000_000_000,
                1_000_000_000_000,
                [
                    Some(785_398_163_397),
                    Some(785_398_163_398),
                    Some(785_398_163_397),
                    Some(785_398_163_397),
                    Some(785_398_163_397),
                    Some(785_398_163_397),
                ],
            ),
            (
                -1_000_000_000_000,
                -1_000_000_000_000,
                [
                    Some(-2_356_194_490_193),
                    Some(-2_356_194_490_192),
                    Some(-2_356_194_490_192),
                    Some(-2_356_194_490_192),
                    Some(-2_356_194_490_192),
                    Some(-2_356_194_490_192),
                ],
            ),
            (
                1_000_000_000_000,
                0,
                [
                    Some(1_570_796_326_794),
                    Some(1_570_796_326_795),
                    Some(1_570_796_326_794),
                    Some(1_570_796_326_795),
                    Some(1_570_796_326_795),
                    Some(1_570_796_326_795),
                ],
            ),
            (
                0,
                -1_000_000_000_000,
                [
                    Some(3_141_592_653_589),
                    Some(3_141_592_653_590),
                    Some(3_141_592_653_589),
                    Some(3_141_592_653_590),
                    Some(3_141_592_653_590),
                    Some(3_141_592_653_590),
                ],
            ),
            (
                3_000_000_000_000,
                4_000_000_000_000,
                [
                    Some(643_501_108_793),
                    Some(643_501_108_794),
                    Some(643_501_108_793),
                    Some(643_501_108_793),
                    Some(643_501_108_793),
                    Some(643_501_108_793),
                ],
            ),
            (
                -3_000_000_000_000,
                4_000_000_000_000,
                [
                    Some(-643_501_108_794),
                    Some(-643_501_108_793),
                    Some(-643_501_108_793),
                    Some(-643_501_108_793),
                    Some(-643_501_108_793),
                    Some(-643_501_108_793),
                ],
            ),
            (
                1_000_000_000_000,
                -2_000_000_000_000,
                [
                    Some(2_677_945_044_588),
                    Some(2_677_945_044_589),
                    Some(2_677_945_044_588),
                    Some(2_677_945_044_589),
                    Some(2_677_945_044_589),
                    Some(2_677_945_044_589),
                ],
            ),
            (
                9_223_372_036_854_775_807,
                1,
                [
                    Some(1_570_796_326_794),
                    Some(1_570_796_326_795),
                    Some(1_570_796_326_794),
                    Some(1_570_796_326_795),
                    Some(1_570_796_326_795),
                    Some(1_570_796_326_795),
                ],
            ),
            (
                1,
                9_223_372_036_854_775_807,
                [Some(0), Some(1), Some(0), Some(0), Some(0), Some(0)],
            ),
            (
                -9_223_372_036_854_775_808,
                -9_223_372_036_854_775_808,
                [
                    Some(-2_356_194_490_193),
                    Some(-2_356_194_490_192),
                    Some(-2_356_194_490_192),
                    Some(-2_356_194_490_192),
                    Some(-2_356_194_490_192),
                    Some(-2_356_194_490_192),
                ],
            ),
            (
                -9_223_372_036_854_775_808,
                9_223_372_036_854_775_807,
                [
                    Some(-785_398_163_398),
                    Some(-785_398_163_397),
                    Some(-785_398_163_397),
                    Some(-785_398_163_397),
                    Some(-785_398_163_397),
                    Some(-785_398_163_397),
                ],
            ),
            (
                9_223_372_036_854_775_807,
                -9_223_372_036_854_775_808,
                [
                    Some(2_356_194_490_192),
                    Some(2_356_194_490_193),
                    Some(2_356_194_490_192),
                    Some(2_356_194_490_192),
                    Some(2_356_194_490_192),
                    Some(2_356_194_490_192),
                ],
            ),
            (
                7,
                1_000,
                [
                    Some(6_999_885_670),
                    Some(6_999_885_671),
                    Some(6_999_885_670),
                    Some(6_999_885_670),
                    Some(6_999_885_670),
                    Some(6_999_885_670),
                ],
            ),
            (
                -1_000,
                7,
                [
                    Some(-1_563_796_441_125),
                    Some(-1_563_796_441_124),
                    Some(-1_563_796_441_124),
                    Some(-1_563_796_441_125),
                    Some(-1_563_796_441_125),
                    Some(-1_563_796_441_125),
                ],
            ),
        ];
        let fx61: Rows = &[
            (
                2_305_843_009_213_693_952,
                2_305_843_009_213_693_952,
                [
                    Some(1_811_004_864_519_280_710),
                    Some(1_811_004_864_519_280_711),
                    Some(1_811_004_864_519_280_710),
                    Some(1_811_004_864_519_280_711),
                    Some(1_811_004_864_519_280_711),
                    Some(1_811_004_864_519_280_711),
                ],
            ),
            (
                -2_305_843_009_213_693_952,
                -2_305_843_009_213_693_952,
                [
                    Some(-5_433_014_593_557_842_132),
                    Some(-5_433_014_593_557_842_131),
                    Some(-5_433_014_593_557_842_131),
                    Some(-5_433_014_593_557_842_132),
                    Some(-5_433_014_593_557_842_132),
                    Some(-5_433_014_593_557_842_132),
                ],
            ),
            (
                2_305_843_009_213_693_952,
                0,
                [
                    Some(3_622_009_729_038_561_421),
                    Some(3_622_009_729_038_561_422),
                    Some(3_622_009_729_038_561_421),
                    Some(3_622_009_729_038_561_421),
                    Some(3_622_009_729_038_561_421),
                    Some(3_622_009_729_038_561_421),
                ],
            ),
            (
                0,
                -2_305_843_009_213_693_952,
                [
                    Some(7_244_019_458_077_122_842),
                    Some(7_244_019_458_077_122_843),
                    Some(7_244_019_458_077_122_842),
                    Some(7_244_019_458_077_122_842),
                    Some(7_244_019_458_077_122_842),
                    Some(7_244_019_458_077_122_842),
                ],
            ),
            (
                2_305_843_009_213_693_952,
                -4_611_686_018_427_387_904,
                [
                    Some(6_174_920_860_123_969_894),
                    Some(6_174_920_860_123_969_895),
                    Some(6_174_920_860_123_969_894),
                    Some(6_174_920_860_123_969_894),
                    Some(6_174_920_860_123_969_894),
                    Some(6_174_920_860_123_969_894),
                ],
            ),
            (
                9_223_372_036_854_775_807,
                1,
                [
                    Some(3_622_009_729_038_561_420),
                    Some(3_622_009_729_038_561_421),
                    Some(3_622_009_729_038_561_420),
                    Some(3_622_009_729_038_561_421),
                    Some(3_622_009_729_038_561_421),
                    Some(3_622_009_729_038_561_421),
                ],
            ),
            (
                1,
                9_223_372_036_854_775_807,
                [Some(0), Some(1), Some(0), Some(0), Some(0), Some(0)],
            ),
            (
                -9_223_372_036_854_775_808,
                -9_223_372_036_854_775_808,
                [
                    Some(-5_433_014_593_557_842_132),
                    Some(-5_433_014_593_557_842_131),
                    Some(-5_433_014_593_557_842_131),
                    Some(-5_433_014_593_557_842_132),
                    Some(-5_433_014_593_557_842_132),
                    Some(-5_433_014_593_557_842_132),
                ],
            ),
            (
                -9_223_372_036_854_775_808,
                9_223_372_036_854_775_807,
                [
                    Some(-1_811_004_864_519_280_711),
                    Some(-1_811_004_864_519_280_710),
                    Some(-1_811_004_864_519_280_710),
                    Some(-1_811_004_864_519_280_711),
                    Some(-1_811_004_864_519_280_711),
                    Some(-1_811_004_864_519_280_711),
                ],
            ),
            (
                9_223_372_036_854_775_807,
                -9_223_372_036_854_775_808,
                [
                    Some(5_433_014_593_557_842_131),
                    Some(5_433_014_593_557_842_132),
                    Some(5_433_014_593_557_842_131),
                    Some(5_433_014_593_557_842_132),
                    Some(5_433_014_593_557_842_132),
                    Some(5_433_014_593_557_842_132),
                ],
            ),
            (
                7,
                1_000,
                [
                    Some(16_140_637_437_529_060),
                    Some(16_140_637_437_529_061),
                    Some(16_140_637_437_529_060),
                    Some(16_140_637_437_529_060),
                    Some(16_140_637_437_529_060),
                    Some(16_140_637_437_529_060),
                ],
            ),
            (
                -1_000,
                7,
                [
                    Some(-3_605_869_091_601_032_361),
                    Some(-3_605_869_091_601_032_360),
                    Some(-3_605_869_091_601_032_360),
                    Some(-3_605_869_091_601_032_361),
                    Some(-3_605_869_091_601_032_361),
                    Some(-3_605_869_091_601_032_361),
                ],
            ),
        ];
        // Fx64<62> holds no angle from 2 radians on.
        let fx62: Rows = &[
            (
                4_611_686_018_427_387_904,
                4_611_686_018_427_387_904,
                [
                    Some(3_622_009_729_038_561_421),
                    Some(3_622_009_729_038_561_422),
                    Some(3_622_009_729_038_561_421),
                    Some(3_622_009_729_038_561_421),
                    Some(3_622_009_729_038_561_421),
                    Some(3_622_009_729_038_561_421),
                ],
            ),
            (
                -4_611_686_018_427_387_904,
                -4_611_686_018_427_387_904,
                [None, None, None, None, None, None],
            ),
            (
                4_611_686_018_427_387_904,
                0,
                [
                    Some(7_244_019_458_077_122_842),
                    Some(7_244_019_458_077_122_843),
                    Some(7_244_019_458_077_122_842),
                    Some(7_244_019_458_077_122_842),
                    Some(7_244_019_458_077_122_842),
                    Some(7_244_019_458_077_122_842),
                ],
            ),
            (
                0,
                -4_611_686_018_427_387_904,
                [None, None, None, None, None, None],
            ),
            (
                4_611_686_018_427_387_904,
                -9_223_372_036_854_775_808,
                [None, None, None, None, None, None],
            ),
            (
                9_223_372_036_854_775_807,
                1,
                [
                    Some(7_244_019_458_077_122_841),
                    Some(7_244_019_458_077_122_842),
                    Some(7_244_019_458_077_122_841),
                    Some(7_244_019_458_077_122_842),
                    Some(7_244_019_458_077_122_842),
                    Some(7_244_019_458_077_122_842),
                ],
            ),
            (
                -9_223_372_036_854_775_808,
                -9_223_372_036_854_775_808,
                [None, None, None, None, None, None],
            ),
            (
                -9_223_372_036_854_775_808,
                9_223_372_036_854_775_807,
                [
                    Some(-3_622_009_729_038_561_422),
                    Some(-3_622_009_729_038_561_421),
                    Some(-3_622_009_729_038_561_421),
                    Some(-3_622_009_729_038_561_421),
                    Some(-3_622_009_729_038_561_421),
                    Some(-3_622_009_729_038_561_421),
                ],
            ),
            (
                9_223_372_036_854_775_807,
                -9_223_372_036_854_775_808,
                [None, None, None, None, None, None],
            ),
            (
                7,
                1_000,
                [
                    Some(32_281_274_875_058_120),
                    Some(32_281_274_875_058_121),
                    Some(32_281_274_875_058_120),
                    Some(32_281_274_875_058_121),
                    Some(32_281_274_875_058_121),
                    Some(32_281_274_875_058_121),
                ],
            ),
            (
                -1_000,
                7,
                [
                    Some(-7_211_738_183_202_064_722),
                    Some(-7_211_738_183_202_064_721),
                    Some(-7_211_738_183_202_064_721),
                    Some(-7_211_738_183_202_064_722),
                    Some(-7_211_738_183_202_064_722),
                    Some(-7_211_738_183_202_064_722),
                ],
            ),
        ];
        let dec18: Rows = &[
            (
                1_000_000_000_000_000_000,
                1_000_000_000_000_000_000,
                [
                    Some(785_398_163_397_448_309),
                    Some(785_398_163_397_448_310),
                    Some(785_398_163_397_448_309),
                    Some(785_398_163_397_448_310),
                    Some(785_398_163_397_448_310),
                    Some(785_398_163_397_448_310),
                ],
            ),
            (
                -1_000_000_000_000_000_000,
                -1_000_000_000_000_000_000,
                [
                    Some(-2_356_194_490_192_344_929),
                    Some(-2_356_194_490_192_344_928),
                    Some(-2_356_194_490_192_344_928),
                    Some(-2_356_194_490_192_344_929),
                    Some(-2_356_194_490_192_344_929),
                    Some(-2_356_194_490_192_344_929),
                ],
            ),
            (
                1_000_000_000_000_000_000,
                0,
                [
                    Some(1_570_796_326_794_896_619),
                    Some(1_570_796_326_794_896_620),
                    Some(1_570_796_326_794_896_619),
                    Some(1_570_796_326_794_896_619),
                    Some(1_570_796_326_794_896_619),
                    Some(1_570_796_326_794_896_619),
                ],
            ),
            (
                0,
                -1_000_000_000_000_000_000,
                [
                    Some(3_141_592_653_589_793_238),
                    Some(3_141_592_653_589_793_239),
                    Some(3_141_592_653_589_793_238),
                    Some(3_141_592_653_589_793_238),
                    Some(3_141_592_653_589_793_238),
                    Some(3_141_592_653_589_793_238),
                ],
            ),
            (
                3_000_000_000_000_000_000,
                4_000_000_000_000_000_000,
                [
                    Some(643_501_108_793_284_386),
                    Some(643_501_108_793_284_387),
                    Some(643_501_108_793_284_386),
                    Some(643_501_108_793_284_387),
                    Some(643_501_108_793_284_387),
                    Some(643_501_108_793_284_387),
                ],
            ),
            (
                -3_000_000_000_000_000_000,
                4_000_000_000_000_000_000,
                [
                    Some(-643_501_108_793_284_387),
                    Some(-643_501_108_793_284_386),
                    Some(-643_501_108_793_284_386),
                    Some(-643_501_108_793_284_387),
                    Some(-643_501_108_793_284_387),
                    Some(-643_501_108_793_284_387),
                ],
            ),
            (
                1_000_000_000_000_000_000,
                -2_000_000_000_000_000_000,
                [
                    Some(2_677_945_044_588_987_122),
                    Some(2_677_945_044_588_987_123),
                    Some(2_677_945_044_588_987_122),
                    Some(2_677_945_044_588_987_122),
                    Some(2_677_945_044_588_987_122),
                    Some(2_677_945_044_588_987_122),
                ],
            ),
            (
                9_223_372_036_854_775_807,
                1,
                [
                    Some(1_570_796_326_794_896_619),
                    Some(1_570_796_326_794_896_620),
                    Some(1_570_796_326_794_896_619),
                    Some(1_570_796_326_794_896_619),
                    Some(1_570_796_326_794_896_619),
                    Some(1_570_796_326_794_896_619),
                ],
            ),
            (
                1,
                9_223_372_036_854_775_807,
                [Some(0), Some(1), Some(0), Some(0), Some(0), Some(0)],
            ),
            (
                -9_223_372_036_854_775_808,
                -9_223_372_036_854_775_808,
                [
                    Some(-2_356_194_490_192_344_929),
                    Some(-2_356_194_490_192_344_928),
                    Some(-2_356_194_490_192_344_928),
                    Some(-2_356_194_490_192_344_929),
                    Some(-2_356_194_490_192_344_929),
                    Some(-2_356_194_490_192_344_929),
                ],
            ),
            (
                -9_223_372_036_854_775_808,
                9_223_372_036_854_775_807,
                [
                    Some(-785_398_163_397_448_310),
                    Some(-785_398_163_397_448_309),
                    Some(-785_398_163_397_448_309),
                    Some(-785_398_163_397_448_310),
                    Some(-785_398_163_397_448_310),
                    Some(-785_398_163_397_448_310),
                ],
            ),
            (
                9_223_372_036_854_775_807,
                -9_223_372_036_854_775_808,
                [
                    Some(2_356_194_490_192_344_928),
                    Some(2_356_194_490_192_344_929),
                    Some(2_356_194_490_192_344_928),
                    Some(2_356_194_490_192_344_929),
                    Some(2_356_194_490_192_344_929),
                    Some(2_356_194_490_192_344_929),
                ],
            ),
            (
                7,
                1_000,
                [
                    Some(6_999_885_670_027_949),
                    Some(6_999_885_670_027_950),
                    Some(6_999_885_670_027_949),
                    Some(6_999_885_670_027_949),
                    Some(6_999_885_670_027_949),
                    Some(6_999_885_670_027_949),
                ],
            ),
            (
                -1_000,
                7,
                [
                    Some(-1_563_796_441_124_868_671),
                    Some(-1_563_796_441_124_868_670),
                    Some(-1_563_796_441_124_868_670),
                    Some(-1_563_796_441_124_868_670),
                    Some(-1_563_796_441_124_868_670),
                    Some(-1_563_796_441_124_868_670),
                ],
            ),
        ];
        let fx0: Rows = &[
            (1, 1, [Some(0), Some(1), Some(0), Some(1), Some(1), Some(1)]),
            (
                -1,
                -1,
                [Some(-3), Some(-2), Some(-2), Some(-2), Some(-2), Some(-2)],
            ),
            (1, 0, [Some(1), Some(2), Some(1), Some(2), Some(2), Some(2)]),
            (
                0,
                -1,
                [Some(3), Some(4), Some(3), Some(3), Some(3), Some(3)],
            ),
            (3, 4, [Some(0), Some(1), Some(0), Some(1), Some(1), Some(1)]),
            (
                -3,
                4,
                [Some(-1), Some(0), Some(0), Some(-1), Some(-1), Some(-1)],
            ),
            (
                1,
                -2,
                [Some(2), Some(3), Some(2), Some(3), Some(3), Some(3)],
            ),
            (
                9_223_372_036_854_775_807,
                1,
                [Some(1), Some(2), Some(1), Some(2), Some(2), Some(2)],
            ),
            (
                1,
                9_223_372_036_854_775_807,
                [Some(0), Some(1), Some(0), Some(0), Some(0), Some(0)],
            ),
            (
                -9_223_372_036_854_775_808,
                -9_223_372_036_854_775_808,
                [Some(-3), Some(-2), Some(-2), Some(-2), Some(-2), Some(-2)],
            ),
            (
                -9_223_372_036_854_775_808,
                9_223_372_036_854_775_807,
                [Some(-1), Some(0), Some(0), Some(-1), Some(-1), Some(-1)],
            ),
            (
                9_223_372_036_854_775_807,
                -9_223_372_036_854_775_808,
                [Some(2), Some(3), Some(2), Some(2), Some(2), Some(2)],
            ),
            (
                7,
                1_000,
                [Some(0), Some(1), Some(0), Some(0), Some(0), Some(0)],
            ),
            (
                -1_000,
                7,
                [Some(-2), Some(-1), Some(-1), Some(-2), Some(-2), Some(-2)],
            ),
        ];
        for (name, scale, rows) in [
            ("Fx64<32>", 1 << 32, fx32),
            ("Dec64<12>", 1_000_000_000_000, dec12),
            ("Fx64<61>", 1 << 61, fx61),
            ("Fx64<62>", 1 << 62, fx62),
            ("Dec64<18>", 1_000_000_000_000_000_000, dec18),
            ("Fx64<0>", 1, fx0),
        ] {
            for &(y, x, want) in rows {
                for (mode, w) in MODES.into_iter().zip(want) {
                    assert_eq!(atan2(y, x, scale, mode), w, "{name} {y} {x} {mode:?}");
                }
            }
        }
    }

    /// The freedom the contract leaves to a nearest mode: the angle of the
    /// point (2^63 - 1, 1) is 2^62 / (2^63 - 1) steps of Fx64<62>, that is
    /// 1/2 + 2^-64. The nearest value is 1. The computed value is exactly
    /// half a step, so the tie rule decides: `NearestTiesEven` returns 0,
    /// at 1/2 + 2^-64 of the true value, within the bound. The directed
    /// modes are right.
    #[test]
    fn nearest_beside_a_half_step() {
        let got = MODES.map(|mode| atan2(1, i64::MAX, 1 << 62, mode));
        assert_eq!(got, [0, 1, 0, 1, 0, 1].map(Some));
        // In Fx64<61> the same point is at 1/4 of a step.
        let got = MODES.map(|mode| atan2(1, i64::MAX, 1 << 61, mode));
        assert_eq!(got, [0, 1, 0, 0, 0, 0].map(Some));
    }

    #[test]
    fn fixed_points_and_the_origin() {
        for mode in MODES {
            for f in 0..=62 {
                assert_eq!(fx_atan2(0, 0, f, mode), None);
                assert_eq!(fx_atan2(0, 1, f, mode), Some(0));
                assert_eq!(fx_atan2(0, i64::MAX, f, mode), Some(0));
            }
            for d in 0..=18 {
                assert_eq!(dec_atan2(0, 0, d, mode), None);
                assert_eq!(dec_atan2(0, 5, d, mode), Some(0));
            }
            // Outside the formats.
            assert_eq!(dec_atan2(1, 1, 19, mode), None);
            // Dec64<18> holds pi; Fx64<62> stops before 2 radians.
            assert!(dec_atan2(0, -1, 18, mode).is_some());
            assert_eq!(fx_atan2(0, -1, 62, mode), None);
            assert!(fx_atan2(0, -1, 61, mode).is_some());
            assert!(fx_atan2(1, 0, 62, mode).is_some());
        }
        // The last angle of Fx64<62> is 2 - 2^-62 radians. tan(2) =
        // -2.18504: the point (-1000, 2186) is just below 2 radians, and
        // (-1000, 2185) just above.
        assert!(fx_atan2(2186, -1000, 62, Rounding::Ceil).is_some());
        assert_eq!(fx_atan2(2185, -1000, 62, Rounding::Floor), None);
        // Below the axis the same angles are negative, and -2 radians is
        // a value, i64::MIN, which no angle rounds to but from below.
        assert!(fx_atan2(-2186, -1000, 62, Rounding::Floor).is_some());
        assert_eq!(fx_atan2(-2185, -1000, 62, Rounding::Ceil), None);
    }

    /// Beside the positive x axis the angle is the quotient less a
    /// correction far below one step: `k` steps, or `k - 1` in the mode
    /// that rounds toward zero. Never above the quotient.
    #[test]
    fn beside_zero_the_results_are_correctly_rounded() {
        for scale in [
            1u64 << 62,
            1 << 61,
            1 << 32,
            1_000_000_000_000_000_000,
            1_000_000,
        ] {
            let one = scale as i64;
            for k in [1i64, 2, 3, 7, 100, 30_000] {
                // k - k^3 / (3 S^2) is within a step of k while k^3 < 3
                // S^2: true of all of these but the largest in the coarse
                // format.
                if (k as u128).pow(3) >= 3 * (scale as u128).pow(2) {
                    assert!(scale == 1_000_000 && k == 30_000);
                    continue;
                }
                for (mode, want) in MODES.into_iter().zip([k - 1, k, k - 1, k, k, k]) {
                    assert_eq!(
                        atan2(k, one, scale, mode),
                        Some(want),
                        "{scale} {k} {mode:?}"
                    );
                    assert_eq!(
                        atan2(-k, one, scale, mode),
                        Some(match mode {
                            Rounding::Floor => -k,
                            Rounding::Ceil => 1 - k,
                            _ => -want,
                        }),
                        "{scale} -{k} {mode:?}"
                    );
                    // The quotient only: the same point three times as far.
                    assert_eq!(
                        atan2(3 * k, one / 2 * 3, scale, mode),
                        atan2(2 * k, one / 2 * 2, scale, mode),
                        "{scale} {k} {mode:?}"
                    );
                }
            }
        }
    }

    /// The result depends on the quotient and the quadrant only.
    #[test]
    fn the_quotient_only() {
        let mut x = 0x9e37_79b9_7f4a_7c15u64;
        for _ in 0..2_000 {
            let y = (next(&mut x) >> 34) as i64 - (1 << 29);
            let v = (next(&mut x) >> 34) as i64 - (1 << 29);
            let k = (next(&mut x) >> 32) as i64 + 1;
            for scale in [1u64 << 62, 1 << 30, 1_000_000_000_000_000_000] {
                for mode in MODES {
                    assert_eq!(
                        atan2(y * k, v * k, scale, mode),
                        atan2(y, v, scale, mode),
                        "{y} {v} {k}"
                    );
                }
            }
        }
    }

    /// `floor(2^130 / (2 pi))`, recomputed.
    #[test]
    fn inverse_of_a_turn() {
        let want = recip_turn().shr(FRAC - 130).low_u128();
        assert_eq!(narrow(INV_TAU), want);
    }

    /// `1 / (2 pi)`, by the reference.
    fn recip_turn() -> Big {
        crate::big::recip_real(&pi().shl(1))
    }

    /// The origin has no angle, in turns either; and no format is out of
    /// range.
    #[test]
    fn turns_of_the_origin() {
        for mode in MODES {
            for f in 0..=62 {
                assert_eq!(fx_atan2_turns(0, 0, f, mode), None);
                assert_eq!(fx_atan2_turns(0, 7, f, mode), Some(0));
            }
            for d in 0..=18 {
                assert_eq!(dec_atan2_turns(0, 0, d, mode), None);
                assert_eq!(dec_atan2_turns(0, 7, d, mode), Some(0));
            }
            assert_eq!(dec_atan2_turns(1, 1, 19, mode), None);
            assert_eq!(dec_atan2_turns(1, 2, 19, mode), None);
        }
    }

    /// Beside an axis or a diagonal, with coordinates near 2^63, the angle
    /// is closer to a whole number of eighths of a turn than the allowance
    /// of the kernel. The interval stops there, and no result is beyond it:
    /// one column per mode (Floor, Ceil, Trunc, ties away, ties to even,
    /// ties up).
    #[test]
    fn turns_beside_the_eight_directions_stay_in_their_octant() {
        const MAX: i64 = i64::MAX;
        const MIN: i64 = i64::MIN;
        // Half a turn is one step of Fx64<1>, a quarter one of Fx64<2>, an
        // eighth one of Fx64<3>.
        let fx: [(u32, i64, i64, [i64; 6]); 7] = [
            // Just below half a turn, on both sides of the axis.
            (1, 1, MIN, [0, 1, 0, 1, 1, 1]),
            (1, -1, MIN, [-1, 0, 0, -1, -1, -1]),
            // Just above zero.
            (1, 1, MAX, [0, 1, 0, 0, 0, 0]),
            // Just below and just above a quarter.
            (2, MAX, 1, [0, 1, 0, 1, 1, 1]),
            (2, MAX, -1, [1, 2, 1, 1, 1, 1]),
            // Just below and just above an eighth.
            (3, MAX - 1, MAX, [0, 1, 0, 1, 1, 1]),
            (3, MAX, MAX - 1, [1, 2, 1, 1, 1, 1]),
        ];
        for (f, y, x, want) in fx {
            for (m, w) in MODES.into_iter().zip(want) {
                assert_eq!(fx_atan2_turns(y, x, f, m), Some(w), "fx {f} {y} {x} {m:?}");
            }
        }
        // Half a turn is five steps of Dec64<1>.
        let dec: [(i64, i64, [i64; 6]); 2] = [
            (1, MIN, [4, 5, 4, 5, 5, 5]),
            (-1, MIN, [-5, -4, -4, -5, -5, -5]),
        ];
        for (y, x, want) in dec {
            for (m, w) in MODES.into_iter().zip(want) {
                assert_eq!(dec_atan2_turns(y, x, 1, m), Some(w), "dec {y} {x} {m:?}");
            }
        }
    }

    /// On an axis or a diagonal the result is the whole number of eighths
    /// of a turn, rounded once: one column per mode (Floor, Ceil, Trunc,
    /// ties away, ties to even, ties up), ties included.
    #[test]
    fn turns_on_the_eight_directions_round_once() {
        type Row = (bool, u32, i64, i64, [i64; 6]);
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
            (true, 2, i64::MIN, i64::MIN, [-2, -1, -1, -2, -2, -1]),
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
            for f in 3..=62u32 {
                let eighth: i64 = 1 << (f - 3);
                assert_eq!(fx_atan2_turns(5, 5, f, m), Some(eighth));
                assert_eq!(fx_atan2_turns(5, -5, f, m), Some(3 * eighth));
                assert_eq!(fx_atan2_turns(-5, 0, f, m), Some(-2 * eighth));
                assert_eq!(fx_atan2_turns(0, -5, f, m), Some(4 * eighth));
            }
            for d in 3..=18u32 {
                let eighth = 10i64.pow(d) / 8;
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
        // 0.316933405.62 and 756808418.38 steps of 2^-32; 0.102416382349566..., and
        // its complements to a quarter and to half a turn.
        let fx: [(i64, i64, [i64; 6]); 3] = [
            (
                1,
                2,
                [
                    316_933_405,
                    316_933_406,
                    316_933_405,
                    316_933_406,
                    316_933_406,
                    316_933_406,
                ],
            ),
            (
                2,
                1,
                [
                    756_808_418,
                    756_808_419,
                    756_808_418,
                    756_808_418,
                    756_808_418,
                    756_808_418,
                ],
            ),
            (
                -2,
                1,
                [
                    -756_808_419,
                    -756_808_418,
                    -756_808_418,
                    -756_808_418,
                    -756_808_418,
                    -756_808_418,
                ],
            ),
        ];
        for (y, x, want) in fx {
            for (m, w) in MODES.into_iter().zip(want) {
                assert_eq!(fx_atan2_turns(y, x, 32, m), Some(w), "fx {y} {x} {m:?}");
            }
        }
        let dec: [(i64, i64, [i64; 6]); 5] = [
            (
                3,
                4,
                [
                    102_416_382_349,
                    102_416_382_350,
                    102_416_382_349,
                    102_416_382_350,
                    102_416_382_350,
                    102_416_382_350,
                ],
            ),
            (
                -3,
                4,
                [
                    -102_416_382_350,
                    -102_416_382_349,
                    -102_416_382_349,
                    -102_416_382_350,
                    -102_416_382_350,
                    -102_416_382_350,
                ],
            ),
            (
                3,
                -4,
                [
                    397_583_617_650,
                    397_583_617_651,
                    397_583_617_650,
                    397_583_617_650,
                    397_583_617_650,
                    397_583_617_650,
                ],
            ),
            (
                4,
                3,
                [
                    147_583_617_650,
                    147_583_617_651,
                    147_583_617_650,
                    147_583_617_650,
                    147_583_617_650,
                    147_583_617_650,
                ],
            ),
            (
                -4,
                -3,
                [
                    -352_416_382_350,
                    -352_416_382_349,
                    -352_416_382_349,
                    -352_416_382_350,
                    -352_416_382_350,
                    -352_416_382_350,
                ],
            ),
        ];
        for (y, x, want) in dec {
            for (m, w) in MODES.into_iter().zip(want) {
                assert_eq!(dec_atan2_turns(y, x, 12, m), Some(w), "dec {y} {x} {m:?}");
            }
        }
    }
}
