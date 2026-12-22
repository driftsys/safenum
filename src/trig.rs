//! Sine and cosine: the argument is reduced by a multiple of pi/2 with a
//! 128-bit inverse of pi, and the result is formed as an exact or
//! near-exact leading term minus a correction computed to a relative
//! precision. See `docs/math/trig.md` for the derivation of the bound.

use crate::Rounding;
use crate::convert::at;
use crate::pow::POW10;
use crate::wide::U128;

/// `2 / pi * 2^128`, rounded down.
const TWO_OVER_PI: U128 = U128 {
    hi: 0xa2f9836e4e441529,
    lo: 0xfc2757d1f534ddc0,
};
/// `2 / (pi * 10^d) * 2^128`, rounded down, for `d` in `0..=9`.
const TWO_OVER_PI_POW10: [U128; 10] = [
    U128 {
        hi: 0xa2f9836e4e441529,
        lo: 0xfc2757d1f534ddc0,
    },
    U128 {
        hi: 0x104c26be3b06ceea,
        lo: 0x99372261cbb87c93,
    },
    U128 {
        hi: 0x01a1371305e714b1,
        lo: 0x0f52503cfac5a60e,
    },
    U128 {
        hi: 0x0029b8b51a30b544,
        lo: 0xe7eea19fb2ad5d67,
    },
    U128 {
        hi: 0x00042c121c381220,
        lo: 0x7d97dcf65eaaefbd,
    },
    U128 {
        hi: 0x00006ace9c6c01d0,
        lo: 0x0c8f2fb23caab192,
    },
    U128 {
        hi: 0x00000aae42d799c8,
        lo: 0x014184c5061111c1,
    },
    U128 {
        hi: 0x000001116d158f60,
        lo: 0xccecf3ad4d681b60,
    },
    U128 {
        hi: 0x0000001b57b55b23,
        lo: 0x47b14b91548a6923,
    },
    U128 {
        hi: 0x00000002bbf8891d,
        lo: 0x20c4edf4eedaa41d,
    },
];
/// `2^128 / 10^d`, rounded down, for `d` in `0..=9`: the inverse of the
/// scale, for the turns of a decimal. The entry of `d = 0` stands for
/// `2^128 - 1` and is never used: a whole number of turns is exact.
pub(crate) const INV_POW10: [U128; 10] = [
    U128 {
        hi: 0xffffffffffffffff,
        lo: 0xffffffffffffffff,
    },
    U128 {
        hi: 0x1999999999999999,
        lo: 0x9999999999999999,
    },
    U128 {
        hi: 0x028f5c28f5c28f5c,
        lo: 0x28f5c28f5c28f5c2,
    },
    U128 {
        hi: 0x004189374bc6a7ef,
        lo: 0x9db22d0e56041893,
    },
    U128 {
        hi: 0x00068db8bac710cb,
        lo: 0x295e9e1b089a0275,
    },
    U128 {
        hi: 0x0000a7c5ac471b47,
        lo: 0x84230fcf80dc3372,
    },
    U128 {
        hi: 0x000010c6f7a0b5ed,
        lo: 0x8d36b4c7f3493858,
    },
    U128 {
        hi: 0x000001ad7f29abca,
        lo: 0xf485787a6520ec08,
    },
    U128 {
        hi: 0x0000002af31dc461,
        lo: 0x1873bf3f70834acd,
    },
    U128 {
        hi: 0x000000044b82fa09,
        lo: 0xb5a52cb98b405447,
    },
];
/// `pi / 2 * 2^62`, rounded.
const HALF_PI: u64 = 0x6487ed5110b4611a;
/// `(pi / 2)^(2k) / (2k)! * 2^62`, rounded, for `k` in `1..=10`: the
/// coefficients of `(1 - cos(pi g / 2)) / g^2` in `g^2`, with alternating
/// signs.
pub(crate) const COS_POLY: [u64; 10] = [
    0x4ef4f326f9177969,
    0x103c1f081b5ac3b3,
    0x0155d3c7e3cbffa0,
    0x000f0fa83448dd5d,
    0x000069b47ca8812a,
    0x000001f9d38a3764,
    0x00000006db893d13,
    0x00000000120c62c3,
    0x000000000025418b,
    0x0000000000003dee,
];
/// `(pi / 2)^(2k) / (2k + 1)! * 2^62`, rounded, for `k` in `1..=9`: the
/// coefficients of `(1 - sin(pi g / 2) / (pi g / 2)) / g^2` in `g^2`, with
/// alternating signs.
pub(crate) const SIN_POLY: [u64; 9] = [
    0x1a51a6625307d323,
    0x033f396805788d8a,
    0x0030d51c8e41b6ce,
    0x0001ac6805cf350a,
    0x0000099c0b552304,
    0x00000026e8e33f56,
    0x0000000075092634,
    0x00000000010fc993,
    0x000000000001f5fa,
];

const ZERO: U128 = U128 { hi: 0, lo: 0 };

/// `a - b`, or zero when `b` is larger.
pub(crate) const fn sat_sub(a: U128, b: U128) -> U128 {
    if a.lt(b) { ZERO } else { a.sub(b) }
}

/// `c[0] - z (c[1] - z (c[2] - ...))` in the units of the coefficients,
/// for `z` in units of 2^-64. The coefficients must decrease.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "n > 0 in the loop; the coefficients decrease by the precondition, so h <= q and the high half of h * z is below h"
)]
pub(crate) const fn poly(c: &[u64], z: u64) -> u64 {
    let mut h = 0u64;
    let mut n = c.len();
    while n > 0 {
        n -= 1;
        let Some(q) = at(c, n) else {
            return 0;
        };
        // The coefficients decrease, so h is at most the next one and the
        // product, below h, cannot exceed q.
        h = q - U128::mul(h, z).hi;
    }
    h
}

/// `m * c / 2^160` split into its nearest integer `q` and the rest `g`,
/// with `|g| <= 1/2`: the integer, whether `g` is negative, and `|g|` in
/// units of 2^-128.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "the high half of a product is at most 2^64 - 2; the parts of each word of g have no bit in common; q < 2^32"
)]
pub(crate) const fn reduce(m: u64, c: U128) -> (u64, bool, U128) {
    // The product on three words: t2, t1, t0.
    let high = U128::mul(m, c.hi);
    let low = U128::mul(m, c.lo);
    let (t1, carry) = high.lo.overflowing_add(low.hi);
    let t2 = high.hi + carry as u64;
    let q = t2 >> 32;
    let g = U128 {
        hi: (t2 << 32) + (t1 >> 32),
        lo: (t1 << 32) + (low.lo >> 32),
    };
    if g.hi >> 63 == 1 {
        (q + 1, true, ZERO.sub(g))
    } else {
        (q, false, g)
    }
}

/// The magnitude of `sin` or `cos` of `pi / 2 * g` times the scale, as an
/// interval in units of 2^-62 of a step: its lower end, its best value and
/// its upper end. `g` is in units of 2^-128, at most 2^127. With `exact`,
/// the leading term of the sine is `exact` steps, known exactly.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "gs counts the leading zeros of a u64, at most 64; b < 2^96 and delta < 2^98, so the shifted values are below 2^42"
)]
pub(crate) const fn magnitude(
    g: U128,
    scale: u32,
    cosine: bool,
    exact: Option<u32>,
) -> (U128, U128, U128) {
    // g = gm * 2^-(64 + gs) and z = g^2 = zm * 2^-(64 + 2 gs), both to a
    // relative precision; z also in units of 2^-64 for the polynomial.
    // The rest of a non-zero argument is above 2^-37 (the closest approach
    // to a multiple of pi / 2), so its high word is never zero; if it were,
    // the shifts below would still be total.
    let gs = g.hi.leading_zeros();
    let gm = g.shl(gs).hi;
    let zm = U128::mul(gm, gm).hi;
    let z = match zm.checked_shr(2 * gs) {
        Some(z) => z,
        None => 0,
    };
    let s = scale as u64;
    // The result is base - delta.
    let (base, base_err, delta) = if cosine {
        // 1 - z B(z): the leading term is the scale.
        let p = U128::mul(zm, poly(&COS_POLY, z)).hi;
        let base = U128 {
            hi: s >> 2,
            lo: s << 62,
        };
        (base, 0, U128::mul(p, s).shr(2 * gs))
    } else {
        // (pi / 2) g (1 - z A(z)): the leading term is x itself when there
        // was no reduction.
        let (base, base_err) = match exact {
            Some(a) => (
                U128 {
                    hi: a as u64 >> 2,
                    lo: (a as u64) << 62,
                },
                0,
            ),
            None => {
                let b = U128::mul(U128::mul(gm, HALF_PI).hi, s).shr(gs);
                (b, 2 + b.shr(58).lo)
            }
        };
        let p = U128::mul(zm, poly(&SIN_POLY, z)).hi;
        (
            base,
            base_err,
            base.mul_shr(U128 { hi: 0, lo: p }, 62).shr(2 * gs),
        )
    };
    // delta is known to a relative 2^-56 and two units.
    let err = U128 {
        hi: 0,
        lo: delta.shr(56).lo + 2,
    };
    let base_err = U128 {
        hi: 0,
        lo: base_err,
    };
    (
        sat_sub(base, delta.add(err).add(base_err)),
        sat_sub(base, delta),
        sat_sub(base, sat_sub(delta, err)).add(base_err),
    )
}

/// The largest scale of the short kernel: 2^16, so `Fx32<F>` up to `F =
/// 16` and `Dec32<D>` up to `D = 4`.
pub(crate) const SHORT_SCALE: u32 = 1 << 16;
/// The terms of each polynomial that the short kernel keeps.
const SHORT_COS_TERMS: usize = 6;
const SHORT_SIN_TERMS: usize = 5;
/// The allowance of the short kernel on its correction, in units of 2^-62
/// relative to one: 2^-35 of one.
const SHORT_ALLOWANCE: u32 = 27;

/// The high half of `a * b`, less at most two: three products of 32 bits
/// in place of four.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "the halves are below 2^32: the first product is at most 2^64 - 2^33 + 1 and each shifted one at most 2^32 - 2"
)]
pub(crate) const fn high3(a: u64, b: u64) -> u64 {
    let (a1, a0) = (a >> 32, a & 0xffff_ffff);
    let (b1, b0) = (b >> 32, b & 0xffff_ffff);
    a1 * b1 + ((a1 * b0) >> 32) + ((a0 * b1) >> 32)
}

/// [`poly`] on the first `terms` coefficients, for `z` in units of 2^-32,
/// below 2^32: two products of 32 bits a step.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "n > 0 in the loop; z and the halves of h are below 2^32, so the two products fit and their sum is at most h; the coefficients decrease by the precondition, so h <= q"
)]
pub(crate) const fn poly_short(c: &[u64], terms: usize, z: u64) -> u64 {
    // The first terms, as a slice of its own: an index past them has no
    // coefficient.
    let Some((c, _)) = c.split_at_checked(terms) else {
        return 0;
    };
    let mut h = 0u64;
    let mut n = c.len();
    while n > 0 {
        n -= 1;
        let Some(q) = at(c, n) else {
            return 0;
        };
        // h * z / 2^32, less at most one.
        h = q - ((h >> 32) * z + (((h & 0xffff_ffff) * z) >> 32));
    }
    h
}

/// [`magnitude`] for a scale of at most [`SHORT_SCALE`], with products of
/// 32 bits: the best value is within 2^-35 of one of the true one, that
/// is 2^27 units for each unit of the scale. The scale is below 2^32 in any
/// case, so its shifts and its product by 4 fit; p < 2^62, so p << 2 fits.
pub(crate) const fn magnitude_short(
    g: U128,
    scale: u32,
    cosine: bool,
    exact: Option<u32>,
) -> (U128, U128, U128) {
    let s = scale as u64;
    // g and z = g^2 in units of 2^-64, without normalisation: the error
    // allowed is absolute. z also in units of 2^-32 for the polynomial.
    let gh = g.hi;
    let z = high3(gh, gh);
    let zt = z >> 32;
    // The result is base - delta.
    let (base, base_err, delta) = if cosine {
        // z B(z) in units of 2^-62, at most 0.3 * 2^62.
        let p = high3(z, poly_short(&COS_POLY, SHORT_COS_TERMS, zt));
        let base = U128 {
            hi: s >> 2,
            lo: s << 62,
        };
        (base, 0, U128::mul(p, s))
    } else {
        // (pi / 2) g in units of 2^-62, within four units.
        let t = high3(gh, HALF_PI);
        let (base, base_err) = match exact {
            Some(a) => (
                U128 {
                    hi: a as u64 >> 2,
                    lo: (a as u64) << 62,
                },
                0,
            ),
            None => (U128::mul(t, s), 4 * s),
        };
        // z A(z) in units of 2^-62, at most 0.11 * 2^62.
        let p = high3(z, poly_short(&SIN_POLY, SHORT_SIN_TERMS, zt));
        (base, base_err, U128::mul(high3(t, p << 2), s))
    };
    // delta is known to 2^27 units for each unit of the scale.
    let err = U128 {
        hi: 0,
        lo: s << SHORT_ALLOWANCE,
    };
    let base_err = U128 {
        hi: 0,
        lo: base_err,
    };
    (
        sat_sub(base, delta.add(err).add(base_err)),
        sat_sub(base, delta),
        sat_sub(base, sat_sub(delta, err)).add(base_err),
    )
}

/// A count of quarter turns: its nearest integer, whether the rest `g` is
/// negative, and `|g| <= 1/2` in units of 2^-128.
type Quarters = (u64, bool, U128);

/// `sin` or `cos` of `quarters` quarter turns, for an angle whose sign is
/// `negative`: whether the result is negative, and the interval of its
/// magnitude as [`magnitude`] gives it. `exact` is the raw value of an
/// angle in radians, the leading term of its sine below one eighth of a
/// turn.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "q is below 2^35: 2^32 as reduce returns it, 2^34 for an angle in turns"
)]
const fn quadrant(
    negative: bool,
    exact: Option<u32>,
    (q, g_negative, g): Quarters,
    scale: u32,
    cosine: bool,
) -> (bool, (U128, U128, U128)) {
    // cos(x) = sin(x + pi / 2). In quarter turns: sin, cos, -sin, -cos.
    let quarter = q + cosine as u64;
    let use_cos = quarter & 1 == 1;
    let exact = if q == 0 && !cosine { exact } else { None };
    // The sine is odd, in the reduced argument and in x.
    let negative = (quarter & 2 == 2) ^ (!use_cos && g_negative) ^ (!cosine && negative);
    let interval = if scale <= SHORT_SCALE {
        magnitude_short(g, scale, use_cos, exact)
    } else {
        magnitude(g, scale, use_cos, exact)
    };
    (negative, interval)
}

/// The quarter turns of a non-zero `x = raw / scale` radians, with `|x| =
/// (a * 2^shift) * c / 2^160` quarter turns.
const fn radians(raw: i32, shift: u32, c: U128) -> Quarters {
    reduce((raw.unsigned_abs() as u64) << shift, c)
}

/// A magnitude in steps of the format, from its interval and its sign,
/// rounded per `mode`.
#[expect(
    clippy::cast_possible_truncation,
    reason = "a sine or a cosine in steps of the format is at most the scale, itself below 2^31"
)]
#[expect(
    clippy::arithmetic_side_effects,
    reason = "0 <= r <= scale < 2^31: its opposite fits"
)]
const fn rounded(negative: bool, (low, mid, high): (U128, U128, U128), mode: Rounding) -> i32 {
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
    // At most the scale.
    let r = wide.shr_round(62, mode).lo as i32;
    if negative { -r } else { r }
}

/// `sin(x)` or `cos(x)` in steps of the format, with the arguments of
/// [`radians`].
const fn sin_cos(raw: i32, shift: u32, c: U128, scale: u32, cosine: bool, mode: Rounding) -> i32 {
    if raw == 0 {
        // The scale is at most 2^30 or 10^9.
        return if cosine { scale.cast_signed() } else { 0 };
    }
    let exact = Some(raw.unsigned_abs());
    let (negative, interval) = quadrant(
        raw.is_negative(),
        exact,
        radians(raw, shift, c),
        scale,
        cosine,
    );
    rounded(negative, interval, mode)
}

/// `sin(x)` and `cos(x)` in steps of the format, from one reduction of the
/// argument: the two values of [`sin_cos`].
const fn pair(raw: i32, shift: u32, c: U128, scale: u32, mode: Rounding) -> (i32, i32) {
    if raw == 0 {
        return (0, scale.cast_signed());
    }
    let exact = Some(raw.unsigned_abs());
    let quarters = radians(raw, shift, c);
    let (sin_negative, sin) = quadrant(raw.is_negative(), exact, quarters, scale, false);
    let (cos_negative, cos) = quadrant(raw.is_negative(), exact, quarters, scale, true);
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
    reason = "q is below 2^35; the scale is below 2^31, so it has an opposite"
)]
const fn of_turns(
    negative: bool,
    quarters: Quarters,
    scale: u32,
    cosine: bool,
    mode: Rounding,
) -> i32 {
    let (q, _, g) = quarters;
    if g.is_zero() {
        // sin, cos, -sin, -cos of zero; the sine is odd in the angle.
        let one = scale.cast_signed();
        let value = match (q + cosine as u64) & 3 {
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
/// into its nearest integer and the rest.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "f is the F of an Fx32, at most 30; a < 2^32, so n < 2^34 and q + 1 fits"
)]
pub(crate) const fn fx_quarters(a: u32, f: u32) -> Quarters {
    // n / 2^f quarter turns.
    let n = (a as u64) << 2;
    let q = n >> f;
    // The fraction bits, brought to the top of 128 bits.
    let g = U128 {
        hi: n & ((1 << f) - 1),
        lo: 0,
    }
    .shl(64 - f);
    if g.hi >> 63 == 1 {
        (q + 1, true, ZERO.sub(g))
    } else {
        (q, false, g)
    }
}

/// The quarter turns of `a / scale` turns for a decimal scale whose
/// inverse is `inv`, up to a multiple of four: the rest is exact when it
/// is zero, and otherwise below the true one by less than 2^-98.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "r < scale <= 10^9: 4 r is below 2^32 and each subtraction is guarded by its comparison; k <= 3 and reduce returns 0 or 1 for a product below one"
)]
pub(crate) const fn dec_quarters(a: u32, scale: u32, inv: U128) -> Quarters {
    // A whole number of turns changes nothing: keep the fraction of a
    // turn, r / scale, and count its quarters. The early return is
    // unreachable: no scale is zero.
    let Some(r) = a.checked_rem(scale) else {
        return (0, false, ZERO);
    };
    let (mut r, s, mut k) = (4 * r as u64, scale as u64, 0);
    if r >= 2 * s {
        r -= 2 * s;
        k += 2;
    }
    if r >= s {
        r -= s;
        k += 1;
    }
    if r == 0 {
        return (k, false, ZERO);
    }
    // r / scale = (r * 2^32) * inv / 2^160, below one.
    let (up, g_negative, g) = reduce(r << 32, inv);
    (k + up, g_negative, g)
}

/// `sin(x)` or `cos(x)` for `x = raw / 2^f`, as a raw value of the same
/// format.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "f is the F of an Fx32, at most 30"
)]
pub(crate) const fn fx_sin_cos(raw: i32, f: u32, cosine: bool, mode: Rounding) -> i32 {
    sin_cos(raw, 32 - f, TWO_OVER_PI, 1 << f, cosine, mode)
}

/// `sin(x)` and `cos(x)` for `x = raw / 2^f`, from one reduction.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "f is the F of an Fx32, at most 30"
)]
pub(crate) const fn fx_sin_cos_pair(raw: i32, f: u32, mode: Rounding) -> (i32, i32) {
    pair(raw, 32 - f, TWO_OVER_PI, 1 << f, mode)
}

/// `sin(x)` or `cos(x)` for `x = raw / 10^d`.
pub(crate) const fn dec_sin_cos(raw: i32, d: usize, cosine: bool, mode: Rounding) -> i32 {
    match (at(&TWO_OVER_PI_POW10, d), at(&POW10, d)) {
        (Some(c), Some(scale)) => sin_cos(raw, 32, c, scale, cosine, mode),
        _ => 0,
    }
}

/// `sin(x)` and `cos(x)` for `x = raw / 10^d`, from one reduction.
pub(crate) const fn dec_sin_cos_pair(raw: i32, d: usize, mode: Rounding) -> (i32, i32) {
    match (at(&TWO_OVER_PI_POW10, d), at(&POW10, d)) {
        (Some(c), Some(scale)) => pair(raw, 32, c, scale, mode),
        _ => (0, 0),
    }
}

/// `sin` or `cos` of `raw / 2^f` turns, as a raw value of the same format.
/// `f` is the F of an Fx32, at most 30.
pub(crate) const fn fx_sin_cos_turns(raw: i32, f: u32, cosine: bool, mode: Rounding) -> i32 {
    let quarters = fx_quarters(raw.unsigned_abs(), f);
    of_turns(raw.is_negative(), quarters, 1 << f, cosine, mode)
}

/// `sin` and `cos` of `raw / 2^f` turns, from one reduction.
pub(crate) const fn fx_sin_cos_turns_pair(raw: i32, f: u32, mode: Rounding) -> (i32, i32) {
    let quarters = fx_quarters(raw.unsigned_abs(), f);
    (
        of_turns(raw.is_negative(), quarters, 1 << f, false, mode),
        of_turns(raw.is_negative(), quarters, 1 << f, true, mode),
    )
}

/// `sin` or `cos` of `raw / 10^d` turns.
pub(crate) const fn dec_sin_cos_turns(raw: i32, d: usize, cosine: bool, mode: Rounding) -> i32 {
    match (at(&INV_POW10, d), at(&POW10, d)) {
        (Some(inv), Some(scale)) => {
            let quarters = dec_quarters(raw.unsigned_abs(), scale, inv);
            of_turns(raw.is_negative(), quarters, scale, cosine, mode)
        }
        _ => 0,
    }
}

/// `sin` and `cos` of `raw / 10^d` turns, from one reduction.
pub(crate) const fn dec_sin_cos_turns_pair(raw: i32, d: usize, mode: Rounding) -> (i32, i32) {
    match (at(&INV_POW10, d), at(&POW10, d)) {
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

    /// The interval of `sin(x)` or `cos(x)` for an angle in radians.
    fn interval(
        raw: i32,
        shift: u32,
        c: U128,
        scale: u32,
        cosine: bool,
    ) -> (bool, (U128, U128, U128)) {
        quadrant(
            raw.is_negative(),
            Some(raw.unsigned_abs()),
            radians(raw, shift, c),
            scale,
            cosine,
        )
    }
    use std::cmp::Ordering;

    const MODES: [Rounding; 6] = [
        Rounding::Floor,
        Rounding::Ceil,
        Rounding::Trunc,
        Rounding::NearestTiesAway,
        Rounding::NearestTiesEven,
        Rounding::NearestTiesUp,
    ];

    fn wide(v: u128) -> U128 {
        U128 {
            hi: (v >> 64) as u64,
            lo: v as u64,
        }
    }

    fn big(v: U128) -> Big {
        Big(std::vec![v.lo, v.hi])
    }

    /// Every constant is the documented value, recomputed by the reference.
    #[test]
    fn tables_are_the_documented_values() {
        let half_pi = pi().shr(1);
        let two_over_pi = recip_real(&half_pi);
        for d in 0..10u32 {
            let want = two_over_pi.div_u64(10u64.pow(d)).shr(FRAC - 128).low_u128();
            assert_eq!(TWO_OVER_PI_POW10[d as usize], wide(want), "{d}");
        }
        assert_eq!(TWO_OVER_PI, TWO_OVER_PI_POW10[0]);
        assert_eq!(HALF_PI as u128, round_at(&half_pi, 62));
        // (pi / 2)^n / n!, for n from 2.
        let mut term = half_pi.clone();
        for n in 2..=21u64 {
            term = term.mul_real(&half_pi).div_u64(n);
            let want = round_at(&term, 62) as u64;
            let k = (n / 2) as usize;
            if n % 2 == 0 {
                assert_eq!(COS_POLY[k - 1], want, "cos {k}");
            } else if k <= SIN_POLY.len() {
                // The sine series is divided by its first term, pi / 2:
                // (pi / 2)^(2k) / (2k + 1)!.
                let want = round_at(&term.mul_real(&recip_real(&half_pi)), 62) as u64;
                assert_eq!(SIN_POLY[k - 1], want, "sin {k}");
            }
        }
        assert_eq!((COS_POLY.len(), SIN_POLY.len()), (10, 9));
    }

    #[test]
    fn polynomial_alternates() {
        // 5 - z (3 - z * 2), with z = 1/4 and 1/2 in units of 2^-64.
        let c = [5 << 60, 3 << 60, 2 << 60];
        assert_eq!(poly(&c, 0), 5 << 60);
        assert_eq!(poly(&c, 1 << 62), (5 << 60) - (5 << 57));
        assert_eq!(poly(&c, 1 << 63), 4 << 60);
        assert_eq!(poly(&[], 1 << 62), 0);
        assert_eq!(poly(&[7], u64::MAX), 7);
    }

    #[test]
    fn reduction_splits_the_product() {
        let half = wide(1 << 127);
        // m / 2^33 quarter turns.
        assert_eq!(reduce(1, half), (0, false, wide(1 << 95)));
        assert_eq!(reduce(5 << 31, half), (1, false, wide(1 << 126)));
        assert_eq!(reduce(7 << 31, half), (2, true, wide(1 << 126)));
        // A tie goes up, with a negative rest.
        assert_eq!(reduce(3 << 32, half), (2, true, wide(1 << 127)));
        assert_eq!(reduce(8 << 32, half), (4, false, wide(0)));
        assert_eq!(reduce(0, half), (0, false, wide(0)));
        // Against the product on big integers, carries included.
        let mut x = 0x9e37_79b9_7f4a_7c15u64;
        let mut next = || {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            x
        };
        let mut cases = std::vec![
            (u64::MAX, wide(u128::MAX)),
            (u64::MAX, wide(1 << 127)),
            (u64::MAX / 3, wide(u128::MAX / 3)),
            (1 << 63, TWO_OVER_PI),
            (3, wide(u128::MAX)),
        ];
        for _ in 0..2_000 {
            cases.push((
                next() >> (next() % 64),
                wide((next() as u128) << 64 | next() as u128),
            ));
        }
        for (m, c) in cases {
            let t = big(c).mul_u64(m);
            let floor = t.shr(160).low_u128() as u64;
            let rest = t.shr(32).low_u128();
            let want = if rest >> 127 == 1 {
                (floor + 1, true, wide(rest.wrapping_neg()))
            } else {
                (floor, false, wide(rest))
            };
            assert_eq!(reduce(m, c), want, "{m} {c:?}");
        }
    }

    /// The format arguments of `interval`: Fx32<F> for `fx`, Dec32<D>
    /// otherwise.
    fn format(fx: bool, n: u32) -> (u32, U128, u32) {
        if fx {
            (32 - n, TWO_OVER_PI, 1 << n)
        } else {
            (32, TWO_OVER_PI_POW10[n as usize], 10u32.pow(n))
        }
    }

    /// The error of the best value against the reference, in units of 2^-62
    /// of a step; the true value must lie in the interval.
    fn kernel_error(fx: bool, n: u32, raw: i32, cosine: bool) -> Big {
        let (shift, c, scale) = format(fx, n);
        let (negative, (low, mid, high)) = interval(raw, shift, c, scale, cosine);
        let (want_negative, y) = sin_cos_ref(raw as i64, scale as u64, scale as u64, cosine);
        let what = std::format!("{fx} {n} {raw} {cosine}");
        assert_eq!(negative, want_negative, "{what}");
        let at = |v: U128| big(v).shl(FRAC - 62);
        assert!(at(low).cmp(&y) != Ordering::Greater, "low {what}");
        assert!(at(high).cmp(&y) != Ordering::Less, "high {what}");
        // The interval is the stated allowance: 2^-56 of the scale, in
        // these units 64 times the scale, and a few units; for the short
        // kernel, 2^27 units and four more for each unit of the scale, on
        // each side.
        let width = high.sub(low);
        let allowed = if scale <= SHORT_SCALE {
            ((2 << SHORT_ALLOWANCE) + 8) * scale as u64
        } else {
            64 * scale as u64 + 16
        };
        assert!(width.hi == 0 && width.lo <= allowed, "width {what}");
        at(mid).abs_diff(&y).shr(FRAC - 62 - 16)
    }

    /// `high3` against the product on 128 bits: the high half, less at
    /// most two.
    #[test]
    fn high3_is_the_high_half_less_at_most_two() {
        let high = |a: u64, b: u64| ((a as u128 * b as u128) >> 64) as u64;
        // By hand: (2^32 + 1)^2 = 2^64 + 2^33 + 1, and the two cross
        // products of 2^32 - 1 by 2^32 each lose nothing.
        assert_eq!(high3((1 << 32) + 1, (1 << 32) + 1), 1);
        assert_eq!(high3(u64::MAX, u64::MAX), u64::MAX - 2);
        assert_eq!(high(u64::MAX, u64::MAX), u64::MAX - 1);
        assert_eq!(high3(0xffff_ffff, 0xffff_ffff), 0);
        assert_eq!(high3(1 << 63, 1 << 63), 1 << 62);
        assert_eq!(high3(3 << 32, 5 << 32), 15);
        // (2^33 - 1)^2 = 2^66 - 2^34 + 1: the high half is 3, and each
        // cross product (2^32 - 1) gives 0 after the shift.
        assert_eq!(high3((1 << 33) - 1, (1 << 33) - 1), 1);
        assert_eq!(high((1 << 33) - 1, (1 << 33) - 1), 3);
        let mut x = 0x9e37_79b9_7f4a_7c15u64;
        let mut seen = [false; 3];
        for i in 0..20_000u32 {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            let a = x >> (i % 40);
            let b = x.rotate_left(29) >> (i % 7);
            let (got, want) = (high3(a, b), high(a, b));
            assert!(got <= want && want - got <= 2, "{a:#x} {b:#x}");
            seen[(want - got) as usize] = true;
        }
        assert_eq!(seen, [true; 3]);
    }

    /// The short polynomial is the long one cut to its first terms, on a
    /// squared argument cut to 32 bits.
    #[test]
    fn short_polynomial_is_the_cut_one() {
        // At zero: the first coefficient. With one term: that coefficient.
        assert_eq!(poly_short(&COS_POLY, 6, 0), COS_POLY[0]);
        assert_eq!(poly_short(&SIN_POLY, 1, 1 << 30), SIN_POLY[0]);
        assert_eq!(poly_short(&SIN_POLY, 0, 1 << 30), 0);
        // By hand, two terms at z = 1/4 (2^30): c0 - c1 / 4, the quotient
        // rounded down in two parts.
        let (c0, c1) = (COS_POLY[0], COS_POLY[1]);
        let quarter = (c1 >> 32 << 30) + (((c1 & 0xffff_ffff) << 30) >> 32);
        assert_eq!(poly_short(&COS_POLY, 2, 1 << 30), c0 - quarter);
        assert_eq!(quarter, c1 >> 2);
        // Against the long evaluation of the same terms: the two differ by
        // the truncations only, less than two units.
        for (c, terms) in [
            (&COS_POLY[..], SHORT_COS_TERMS),
            (&SIN_POLY[..], SHORT_SIN_TERMS),
        ] {
            for z in [1u64, 12_345, 1 << 20, (1 << 30) - 1, 1 << 30] {
                let (short, long) = (poly_short(c, terms, z), poly(&c[..terms], z << 32));
                assert!(short >= long && short - long <= 2, "{terms} {z}");
            }
        }
        // The terms cut change the value: by the seventh coefficient of
        // the cosine at one quarter, 2^-12 of it.
        let cut = poly_short(&COS_POLY, 7, 1 << 30) - poly_short(&COS_POLY, 6, 1 << 30);
        assert!(cut.abs_diff(COS_POLY[6] >> 12) <= 2, "{cut}");
        let cut = poly_short(&SIN_POLY, 5, 1 << 30) - poly_short(&SIN_POLY, 6, 1 << 30);
        assert!(cut.abs_diff(SIN_POLY[5] >> 10) <= 2, "{cut}");
    }

    /// The interval of the short kernel is its best value moved by the
    /// stated allowances, and its upper end stops at an exact leading term.
    #[test]
    fn short_interval_is_the_stated_allowance() {
        let unit = |v: u64| wide((v as u128) << 62);
        let s = 1u64 << 16;
        let allowance = wide((s as u128) << 27);
        // g = 1/4 of a quarter turn, a sixteenth of a turn: z = 1/16.
        let g = wide(1 << 126);
        // The cosine: the leading term is exact.
        let (low, mid, high) = magnitude_short(g, 1 << 16, true, None);
        assert_eq!(mid.sub(low), allowance);
        assert_eq!(high.sub(mid), allowance);
        // cos(pi / 8) = 0.92387953...: 60547.3 steps.
        assert_eq!(mid.shr(62).lo, 60_547);
        // The sine, leading term computed: four more units for each unit
        // of the scale.
        let more = allowance.add(wide(4 * s as u128));
        let (low, mid, high) = magnitude_short(g, 1 << 16, false, None);
        assert_eq!(mid.sub(low), more);
        assert_eq!(high.sub(mid), more);
        // sin(pi / 8) = 0.38268343...: 25079.5 steps.
        assert!(mid.shr(62).lo == 25_079 || mid.shr(62).lo == 25_080);
        // The sine, leading term exact (any value: the kernel takes it as
        // given).
        let (low, mid, high) = magnitude_short(g, 1 << 16, false, Some(25_736));
        assert_eq!(mid.sub(low), allowance);
        assert_eq!(high.sub(mid), allowance);
        assert!(high.lt(unit(25_736)));
        // A correction below the allowance: the upper end is the leading
        // term itself, and the lower end is below it.
        let tiny = wide(1 << 90);
        let (low, mid, high) = magnitude_short(tiny, 1 << 16, true, None);
        assert_eq!(high, unit(s));
        assert_eq!(mid, unit(s));
        assert_eq!(unit(s).sub(low), allowance);
        let (low, _, high) = magnitude_short(tiny, 1 << 16, false, Some(3));
        assert_eq!(high, unit(3));
        assert_eq!(unit(3).sub(low), allowance);
        // A leading term below the allowance: the lower end stops at zero
        // and the upper end is above it.
        let (low, mid, high) = magnitude_short(tiny, 1 << 16, false, None);
        assert!(low.is_zero() && mid.lt(high));
        // The scale of one: the same allowances, for one unit of the scale.
        let (low, mid, high) = magnitude_short(g, 1, false, None);
        assert_eq!(mid.sub(low), wide((1 << 27) + 4));
        assert_eq!(high.sub(mid), wide((1 << 27) + 4));
    }

    /// The leading term of the cosine of the full kernel is the scale, in
    /// units of 2^-62 of a step, whatever its low bits: the formats that
    /// reach this kernel have a scale that is a multiple of four, so the
    /// low word of that term is tested here, on a scale that is not. The
    /// angle is 2^-44 of a quarter turn, whose cosine is one less 2^-88.
    #[test]
    fn full_cosine_starts_from_the_scale() {
        let g = U128 { hi: 1 << 20, lo: 0 };
        for (scale, hi, lo) in [(1u32, 0u64, 1u64 << 62), (10, 2, 1 << 63), (3, 0, 3 << 62)] {
            let (low, mid, high) = magnitude(g, scale, true, None);
            assert_eq!(mid.hi, hi, "{scale}");
            let short = lo.wrapping_sub(mid.lo);
            assert!(short < 64, "{scale}: {short}");
            assert!(!mid.lt(low) && !high.lt(mid), "{scale}");
        }
    }

    /// The short kernel serves the scales up to 2^16 and no other.
    #[test]
    fn short_kernel_is_for_the_small_scales() {
        let g = wide(1 << 126);
        let quarters = (0, false, g);
        for (scale, short) in [
            (1, true),
            (10_000, true),
            (1 << 16, true),
            ((1 << 16) + 1, false),
            (100_000, false),
            (1 << 17, false),
            (1 << 30, false),
        ] {
            for cosine in [false, true] {
                let (_, got) = quadrant(false, None, quarters, scale, cosine);
                let (short_one, long_one) = (
                    magnitude_short(g, scale, cosine, None),
                    magnitude(g, scale, cosine, None),
                );
                assert_ne!(short_one, long_one);
                assert_eq!(got, if short { short_one } else { long_one }, "{scale}");
            }
        }
    }

    /// The best value of the short kernel against the reference, on a
    /// denser sample of the formats it serves: within the derived bound.
    #[test]
    fn short_kernel_is_within_its_bound() {
        let mut x = 0x9e37_79b9_7f4a_7c15u64;
        let mut worst = 0u128;
        for (fx, n) in [(true, 16), (true, 13), (true, 5), (false, 4), (false, 2)] {
            let (shift, c, scale) = format(fx, n);
            for i in 0..6_000u32 {
                x ^= x << 13;
                x ^= x >> 7;
                x ^= x << 17;
                let raw = ((x as i32) >> ((x >> 40) % 31)) | 1;
                let (_, (low, mid, high)) = interval(raw, shift, c, scale, i % 2 == 0);
                let (_, y) = sin_cos_ref(raw as i64, scale as u64, scale as u64, i % 2 == 0);
                let at = |v: U128| big(v).shl(FRAC - 62);
                assert!(at(low).cmp(&y) != Ordering::Greater, "low {fx} {n} {raw}");
                assert!(at(high).cmp(&y) != Ordering::Less, "high {fx} {n} {raw}");
                // In units of 2^-62 relative to one.
                let e = at(mid).abs_diff(&y).shr(FRAC - 62).low_u128() / scale as u128;
                worst = worst.max(e);
            }
        }
        // Derived in docs/math/trig.md: below 2^26.1 units. The measured
        // worst case recorded in the book: 2^25.9.
        assert!(worst < 71_930_000, "{worst}");
        assert!(worst > 1 << 25, "{worst}");
    }

    /// Documented behaviour of the short kernel: a true result within its
    /// allowance, 2^-34 of the scale, of a representable value makes a
    /// directed mode step outward, and one within half of that of the
    /// middle of two values lets a nearest mode take either. Three of the
    /// arguments found by comparing the two kernels on every positive
    /// argument of `Fx32<16>` and of `Dec32<4>`.
    #[test]
    fn short_kernel_steps_outward_beside_a_boundary() {
        use Rounding::*;
        let get = |cosine, mode| fx_sin_cos(510_752, 16, cosine, mode);
        // sin: 65 415.999 999 12 steps, just below a value.
        assert_eq!(get(false, Floor), 65_415);
        assert_eq!(get(false, Trunc), 65_415);
        assert_eq!(get(false, Ceil), 65_417);
        assert_eq!(get(false, NearestTiesEven), 65_416);
        // cos: 60 075.000 000 54 steps, just above a value.
        let get = |mode| fx_sin_cos(1_208_381, 16, true, mode);
        assert_eq!(get(Floor), 60_074);
        assert_eq!(get(Ceil), 60_076);
        assert_eq!(get(NearestTiesAway), 60_075);
        // sin: -7 729.500 000 02 steps, just beyond the middle of two
        // values; the three nearest modes take the nearer side of zero.
        let get = |mode| dec_sin_cos(5_646_032, 4, false, mode);
        for mode in [NearestTiesAway, NearestTiesEven, NearestTiesUp] {
            assert_eq!(get(mode), -7_729);
        }
        assert_eq!(get(Floor), -7_730);
        assert_eq!(get(Ceil), -7_729);
        assert_eq!(get(Trunc), -7_729);
    }

    /// The raw value closest to a multiple of pi / 2 in each format (from
    /// the continued fraction of 2 / (pi * scale)): `(fx, n, raw)`.
    const CLOSEST: [(bool, u32, i32); 41] = [
        (true, 0, 534_483_448),
        (true, 1, 1_068_966_896),
        (true, 2, 2_137_933_792),
        (true, 3, 411_557_987),
        (true, 4, 411_557_987),
        (true, 5, 411_557_987),
        (true, 6, 411_557_987),
        (true, 7, 823_115_974),
        (true, 8, 1_646_231_948),
        (true, 9, 870_743_725),
        (true, 10, 1_741_487_450),
        (true, 11, 680_232_721),
        (true, 12, 680_232_721),
        (true, 13, 1_360_465_442),
        (true, 14, 843_855_311),
        (true, 15, 1_877_075_573),
        (true, 16, 1_877_075_573),
        (true, 17, 1_877_075_573),
        (true, 18, 1_119_615_769),
        (true, 19, 395_303_839),
        (true, 20, 395_303_839),
        (true, 21, 395_303_839),
        (true, 22, 395_303_839),
        (true, 23, 395_303_839),
        (true, 24, 395_303_839),
        (true, 25, 790_607_678),
        (true, 26, 1_581_215_356),
        (true, 27, 1_686_629_713),
        (true, 28, 1_686_629_713),
        (true, 29, 1_686_629_713),
        (true, 30, 1_686_629_713),
        (false, 0, 534_483_448),
        (false, 1, 657_408_909),
        (false, 2, 1_886_663_519),
        (false, 3, 1_031_031_439),
        (false, 4, 2_062_062_878),
        (false, 5, 848_858_335),
        (false, 6, 240_331_838),
        (false, 7, 879_645_943),
        (false, 8, 471_238_898),
        (false, 9, 1_570_796_327),
    ];

    #[test]
    fn kernel_contains_the_true_value() {
        // The worst error of the full kernel and of the short one.
        let mut worst = [Big::zero(), Big::zero()];
        let mut check = |fx: bool, n: u32, raw: i32| {
            for cosine in [false, true] {
                let scale = format(fx, n).2;
                // In units of 2^-62 of the scale: the error relative to one.
                let err = kernel_error(fx, n, raw, cosine).div_u64(scale as u64);
                let worst = &mut worst[(scale <= SHORT_SCALE) as usize];
                if err.cmp(worst) == Ordering::Greater {
                    *worst = err;
                }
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
            for n in 0..if fx { 31 } else { 10 } {
                let one = format(fx, n).2 as i64;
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
                    i32::MAX as i64,
                    i32::MIN as i64,
                ]);
                for _ in 0..40 {
                    x ^= x << 13;
                    x ^= x >> 7;
                    x ^= x << 17;
                    raws.push(x as i32 as i64);
                    raws.push((x >> 20) as i64 % (8 * one + 1));
                }
                for raw in raws {
                    if raw != 0 && raw >= i32::MIN as i64 && raw <= i32::MAX as i64 {
                        check(fx, n, raw as i32);
                        check(fx, n, (-raw).max(i32::MIN as i64) as i32);
                    }
                }
            }
        }
        // Derived in docs/math/trig.md: below 2^-57 of one, that is 32
        // units of 2^-62. The measured worst case recorded in the book.
        // In 65536ths of a unit.
        let [worst, short] = worst.map(|w| w.low_u128());
        assert!(worst < 32 << 16, "{worst}");
        // Recorded in the book: 0.77 unit.
        assert!(worst > 48_000 && worst < 54_000, "{worst}");
        // The short kernel: derived below 2^26.1 units, and 2^25.9
        // recorded in the book.
        assert!(short < 71_930_000 << 16, "{short}");
        assert!(short > 60_000_000 << 16, "{short}");
    }

    #[test]
    fn zero_is_exact() {
        for mode in MODES {
            for f in 0..=30 {
                assert_eq!(fx_sin_cos(0, f, false, mode), 0);
                assert_eq!(fx_sin_cos(0, f, true, mode), 1 << f);
            }
            for d in 0..=9 {
                assert_eq!(dec_sin_cos(0, d, false, mode), 0);
                assert_eq!(dec_sin_cos(0, d, true, mode), 10i32.pow(d as u32));
            }
            assert_eq!(dec_sin_cos(1, 10, false, mode), 0);
        }
    }

    /// One column per mode: Floor, Ceil, Trunc, Away, Even, Up.
    #[test]
    fn rounds_once_in_every_mode() {
        // Fx32<16>. sin(1) = 0.84147098...: 55146.64 steps. cos(1) =
        // 0.54030230...: 35409.25. cos(2) = -0.41614683...: -27272.60.
        // sin(4) = -0.75680249...: -49597.81. cos(4) = -0.65364362...:
        // -42837.19. sin(5.5) = -0.70554032...: -46238.29.
        let one = 1 << 16;
        let cases = [
            (one, false, [55_146, 55_147, 55_146, 55_147, 55_147, 55_147]),
            (
                -one,
                false,
                [-55_147, -55_146, -55_146, -55_147, -55_147, -55_147],
            ),
            (one, true, [35_409, 35_410, 35_409, 35_409, 35_409, 35_409]),
            (-one, true, [35_409, 35_410, 35_409, 35_409, 35_409, 35_409]),
            (
                2 * one,
                true,
                [-27_273, -27_272, -27_272, -27_273, -27_273, -27_273],
            ),
            (
                4 * one,
                false,
                [-49_598, -49_597, -49_597, -49_598, -49_598, -49_598],
            ),
            (
                -4 * one,
                false,
                [49_597, 49_598, 49_597, 49_598, 49_598, 49_598],
            ),
            (
                4 * one,
                true,
                [-42_838, -42_837, -42_837, -42_837, -42_837, -42_837],
            ),
            (
                11 * one / 2,
                false,
                [-46_239, -46_238, -46_238, -46_238, -46_238, -46_238],
            ),
        ];
        for (raw, cosine, want) in cases {
            for (mode, w) in MODES.into_iter().zip(want) {
                assert_eq!(
                    fx_sin_cos(raw, 16, cosine, mode),
                    w,
                    "{raw} {cosine} {mode:?}"
                );
            }
        }
        // Dec32<4>. sin(0.5) = 0.47942553..., cos(0.5) = 0.87758256...,
        // sin(3) = 0.14112000..., cos(3) = -0.98999249..., sin(100) =
        // -0.50636564..., cos(100) = 0.86231887...
        let cases = [
            (5_000, false, [4_794, 4_795, 4_794, 4_794, 4_794, 4_794]),
            (5_000, true, [8_775, 8_776, 8_775, 8_776, 8_776, 8_776]),
            (30_000, false, [1_411, 1_412, 1_411, 1_411, 1_411, 1_411]),
            (
                30_000,
                true,
                [-9_900, -9_899, -9_899, -9_900, -9_900, -9_900],
            ),
            (
                1_000_000,
                false,
                [-5_064, -5_063, -5_063, -5_064, -5_064, -5_064],
            ),
            (1_000_000, true, [8_623, 8_624, 8_623, 8_623, 8_623, 8_623]),
        ];
        for (raw, cosine, want) in cases {
            for (mode, w) in MODES.into_iter().zip(want) {
                assert_eq!(
                    dec_sin_cos(raw, 4, cosine, mode),
                    w,
                    "{raw} {cosine} {mode:?}"
                );
            }
        }
    }

    /// The same table for the kernel of the fine formats, which the two
    /// formats above no longer reach. One column per mode: Floor, Ceil,
    /// Trunc, Away, Even, Up.
    #[test]
    fn fine_formats_round_once_in_every_mode() {
        // Fx32<24>. sin(1): 14117540.47 steps. cos(1): 9064768.49.
        // cos(2): -6981785.36. sin(-4): 12697038.93. sin(5.5):
        // -11837002.44.
        let one = 1 << 24;
        let (a, b, c, d, e) = (14_117_540, 9_064_768, 6_981_785, 12_697_038, 11_837_002);
        let cases = [
            (one, false, [a, a + 1, a, a, a, a]),
            (-one, false, [-a - 1, -a, -a, -a, -a, -a]),
            (one, true, [b, b + 1, b, b, b, b]),
            (2 * one, true, [-c - 1, -c, -c, -c, -c, -c]),
            (-4 * one, false, [d, d + 1, d, d + 1, d + 1, d + 1]),
            (11 * one / 2, false, [-e - 1, -e, -e, -e, -e, -e]),
        ];
        for (raw, cosine, want) in cases {
            for (mode, w) in MODES.into_iter().zip(want) {
                assert_eq!(
                    fx_sin_cos(raw, 24, cosine, mode),
                    w,
                    "{raw} {cosine} {mode:?}"
                );
            }
        }
        // Dec32<6>. sin(0.5) = 0.4794255386..., cos(3) = -0.9899924966...,
        // sin(100) = -0.5063656411...
        let cases = [
            (
                500_000,
                false,
                [479_425, 479_426, 479_425, 479_426, 479_426, 479_426],
            ),
            (
                3_000_000,
                true,
                [-989_993, -989_992, -989_992, -989_992, -989_992, -989_992],
            ),
            (
                100_000_000,
                false,
                [-506_366, -506_365, -506_365, -506_366, -506_366, -506_366],
            ),
        ];
        for (raw, cosine, want) in cases {
            for (mode, w) in MODES.into_iter().zip(want) {
                assert_eq!(
                    dec_sin_cos(raw, 6, cosine, mode),
                    w,
                    "{raw} {cosine} {mode:?}"
                );
            }
        }
    }

    /// Beside zero the results are the correctly rounded ones, in the
    /// finest formats too: sin(x) is just below x and cos(x) just below
    /// one, by less than any error allowance on the result.
    #[test]
    fn beside_zero_the_results_are_correctly_rounded() {
        for (fx, n) in [
            (true, 30),
            (true, 29),
            (true, 16),
            (false, 9),
            (false, 8),
            (false, 4),
        ] {
            let (shift, c, scale) = format(fx, n);
            let one = scale as i32;
            for raw in [1i32, 2, 3, 7, 100, 1_000] {
                // x - x^3 / 6 is within a step of x while raw^3 < 6 S^2,
                // and 1 - x^2 / 2 within a step of one while raw^2 < 2 S:
                // true of all of these but the largest in the two coarse
                // formats.
                let (r, s) = (raw as u64, scale as u64);
                if r * r >= 2 * s {
                    assert!(s <= 1 << 16 && r >= 100);
                    continue;
                }
                for (mode, w) in MODES
                    .into_iter()
                    .zip([raw - 1, raw, raw - 1, raw, raw, raw])
                {
                    assert_eq!(
                        sin_cos(raw, shift, c, scale, false, mode),
                        w,
                        "{fx} {n} {raw}"
                    );
                    assert_eq!(sin_cos(-raw, shift, c, scale, false, mode), {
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
                    assert_eq!(
                        sin_cos(raw, shift, c, scale, true, mode),
                        w,
                        "{fx} {n} {raw}"
                    );
                    assert_eq!(
                        sin_cos(-raw, shift, c, scale, true, mode),
                        w,
                        "{fx} {n} -{raw}"
                    );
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
            (true, 30, 1_686_629_713),
            (true, 29, 843_314_857),
            (false, 9, 1_570_796_327),
        ] {
            let (shift, c, scale) = format(fx, n);
            let one = scale as i32;
            for (mode, w) in MODES
                .into_iter()
                .zip([one - 1, one, one - 1, one, one, one])
            {
                assert_eq!(
                    sin_cos(raw, shift, c, scale, false, mode),
                    w,
                    "{fx} {n} {mode:?}"
                );
                assert_eq!(
                    sin_cos(raw - 1, shift, c, scale, false, mode),
                    w,
                    "{fx} {n} {mode:?}"
                );
                assert_eq!(
                    sin_cos(raw + 1, shift, c, scale, false, mode),
                    w,
                    "{fx} {n} {mode:?}"
                );
            }
            // And the cosine is beside zero, of either sign.
            for mode in MODES {
                assert!(sin_cos(raw, shift, c, scale, true, mode).abs() <= 1);
            }
        }
    }

    /// The magnitude never exceeds one, in any mode, at the arguments
    /// nearest to the multiples of a quarter turn.
    #[test]
    fn never_above_one() {
        for (fx, n, raw) in CLOSEST {
            let (shift, c, scale) = format(fx, n);
            for mode in MODES {
                for r in [raw, -raw, raw - 1, raw.saturating_add(1)] {
                    for cosine in [false, true] {
                        let got = sin_cos(r, shift, c, scale, cosine, mode);
                        assert!(
                            got.unsigned_abs() <= scale,
                            "{fx} {n} {r} {cosine} {mode:?}"
                        );
                    }
                }
            }
        }
    }

    /// The formats of the rows of [`turns_round_once_in_every_mode`].
    const FX_ROW: u32 = 16;
    const DEC_ROW: usize = 6;

    /// `floor(2^128 / 10^d)`, recomputed.
    #[test]
    fn inverse_powers_of_ten() {
        assert_eq!(INV_POW10[0], wide(u128::MAX));
        for d in 1..10u32 {
            let want = Big::from_u64(1).shl(128).div_u64(10u64.pow(d));
            assert_eq!(INV_POW10[d as usize], wide(want.low_u128()), "{d}");
        }
    }

    #[test]
    fn binary_turns_reduce_exactly() {
        assert_eq!(fx_quarters(0, 7), (0, false, wide(0)));
        assert_eq!(fx_quarters(1, 2), (1, false, wide(0)));
        assert_eq!(fx_quarters(3, 0), (12, false, wide(0)));
        assert_eq!(fx_quarters(3, 1), (6, false, wide(0)));
        // An eighth of a turn is half a quarter: the tie goes up.
        assert_eq!(fx_quarters(1, 3), (1, true, wide(1 << 127)));
        assert_eq!(fx_quarters(1, 4), (0, false, wide(1 << 126)));
        assert_eq!(fx_quarters(7, 4), (2, true, wide(1 << 126)));
        assert_eq!(fx_quarters(1, 30), (0, false, wide(1 << 100)));
        assert_eq!(
            fx_quarters(u32::MAX, 0),
            (4 * u32::MAX as u64, false, wide(0))
        );
        assert_eq!(fx_quarters(u32::MAX, 30), (16, true, wide(1 << 100)));
        // Against the shift on big integers: a * 2^(2 - f), in 2^-128.
        let mut x = 0x2545_f491_4f6c_dd1du64;
        for f in 0..=30u32 {
            for _ in 0..200 {
                x ^= x << 13;
                x ^= x >> 7;
                x ^= x << 17;
                let a = (x >> 32) as u32 >> (x % 32);
                let t = Big::from_u64(a as u64).shl(130 - f);
                let (floor, rest) = (t.shr(128).low_u128() as u64, t.low_u128());
                let want = if rest >> 127 == 1 {
                    (floor + 1, true, wide(rest.wrapping_neg()))
                } else {
                    (floor, false, wide(rest))
                };
                assert_eq!(fx_quarters(a, f), want, "{a} {f}");
            }
        }
    }

    /// The decimal reduction drops the whole turns, is exact at a whole
    /// number of quarter turns, and elsewhere is below the true count by
    /// less than 2^-98, never zero.
    #[test]
    fn decimal_turns_reduce_within_the_bound() {
        assert_eq!(dec_quarters(0, 100, INV_POW10[2]), (0, false, wide(0)));
        assert_eq!(dec_quarters(25, 100, INV_POW10[2]), (1, false, wide(0)));
        assert_eq!(dec_quarters(50, 100, INV_POW10[2]), (2, false, wide(0)));
        assert_eq!(dec_quarters(75, 100, INV_POW10[2]), (3, false, wide(0)));
        assert_eq!(dec_quarters(975, 100, INV_POW10[2]), (3, false, wide(0)));
        assert_eq!(dec_quarters(7, 1, INV_POW10[0]), (0, false, wide(0)));
        assert_eq!(dec_quarters(15, 10, INV_POW10[1]), (2, false, wide(0)));
        let mut x = 0x9e37_79b9_7f4a_7c15u64;
        for d in 0..10u32 {
            let scale = 10u32.pow(d);
            let mut cases = std::vec![1, 2, scale / 8, scale / 8 + 1, scale - 1, u32::MAX];
            for k in 0..=16 {
                cases.extend([
                    (k * scale as u64 / 16) as u32,
                    (k * scale as u64 / 16) as u32 + 1,
                ]);
            }
            for _ in 0..200 {
                x ^= x << 13;
                x ^= x >> 7;
                x ^= x << 17;
                cases.push((x >> 32) as u32 >> (x % 32));
            }
            for a in cases {
                let (k, negative, g) = dec_quarters(a, scale, INV_POW10[d as usize]);
                let r = 4 * (a % scale) as u64;
                if r.is_multiple_of(scale as u64) {
                    assert_eq!(
                        (k, negative, g),
                        (r / scale as u64, false, wide(0)),
                        "{a} {d}"
                    );
                    continue;
                }
                assert!(
                    !g.is_zero() && (g.hi >> 63 == 0 || (g.hi, g.lo) == (1 << 63, 0)),
                    "{a} {d}"
                );
                let rest = big(g).shl(FRAC - 128);
                let got = if negative {
                    Big::real(k).sub(&rest)
                } else {
                    Big::real(k).add(&rest)
                };
                // The reference quotient is itself 2^-256 short at most.
                let want = Big::real(r).div_u64(scale as u64);
                let short = want.add(&Big::from_u64(1)).sub(&got);
                assert!(
                    short.cmp(&Big::from_u64(1).shl(FRAC - 98)) == Ordering::Less,
                    "{a} {d}"
                );
            }
        }
    }

    /// `sin`, `cos`, `-sin`, `-cos` of zero, by the quarter.
    fn at_quarter(k: i64, cosine: bool, one: i32) -> i32 {
        [0, one, 0, -one][(k + cosine as i64).rem_euclid(4) as usize]
    }

    /// A whole number of quarter turns gives 0, 1 or -1 exactly, in every
    /// mode and on both sides of zero, many turns away included.
    #[test]
    fn quarter_turns_are_exact() {
        for m in MODES {
            for k in -9i64..=9 {
                for f in 2..=30u32 {
                    let one: i32 = 1 << f;
                    for far in [0, (i32::MAX / one - 3).max(0)] {
                        let Some(raw) = (one / 4).checked_mul(k as i32 + 4 * far.min(i32::MAX / 8))
                        else {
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
                    let (raw, one) = (k as i32, 1 << f);
                    for cosine in [false, true] {
                        assert_eq!(
                            fx_sin_cos_turns(raw, f, cosine, m),
                            at_quarter(per * k, cosine, one),
                            "fx {f} {raw} {cosine}"
                        );
                    }
                }
                for d in 0..=9u32 {
                    let one = 10i32.pow(d);
                    // A quarter of the scale is a whole number from two
                    // decimals, a half from one.
                    let (step, per) = match d {
                        0 => (1, 4),
                        1 => (5, 2),
                        _ => (one / 4, 1),
                    };
                    for far in [0, i32::MAX / one / 2] {
                        let Some(raw) = step.checked_mul(k as i32).and_then(|r| {
                            r.checked_add(if k < 0 { -far * one } else { far * one })
                        }) else {
                            continue;
                        };
                        for cosine in [false, true] {
                            assert_eq!(
                                dec_sin_cos_turns(raw, d as usize, cosine, m),
                                at_quarter(per * k, cosine, one),
                                "dec {d} {raw} {cosine} {m:?}"
                            );
                        }
                        let pair = (
                            at_quarter(per * k, false, one),
                            at_quarter(per * k, true, one),
                        );
                        assert_eq!(
                            dec_sin_cos_turns_pair(raw, d as usize, m),
                            pair,
                            "dec {d} {raw}"
                        );
                    }
                }
            }
        }
    }

    /// One column per mode: Floor, Ceil, Trunc, then the three nearest.
    /// The true values are in the comments.
    #[test]
    fn turns_round_once_in_every_mode() {
        type Row = (bool, bool, i32, [i32; 6]);
        // (fx, cosine, raw, results).
        let rows: [Row; 15] = [
            // sin(1/8 turn) = 46340.95 steps
            (
                true,
                false,
                8192,
                [46340, 46341, 46340, 46341, 46341, 46341],
            ),
            // sin(1/16 turn) = 25079.54 steps
            (
                true,
                false,
                4096,
                [25079, 25080, 25079, 25080, 25080, 25080],
            ),
            // cos(1/16 turn) = 60547.37 steps
            (true, true, 4096, [60547, 60548, 60547, 60547, 60547, 60547]),
            // the cosine is even
            (
                true,
                true,
                -4096,
                [60547, 60548, 60547, 60547, 60547, 60547],
            ),
            // the sine is odd: the magnitude is rounded, then the sign applied
            (
                true,
                false,
                -4096,
                [-25080, -25079, -25079, -25080, -25080, -25080],
            ),
            // cos(3/8 turn) = -46340.95 steps
            (
                true,
                true,
                24576,
                [-46341, -46340, -46340, -46341, -46341, -46341],
            ),
            // five turns further
            (
                true,
                true,
                352256,
                [-46341, -46340, -46340, -46341, -46341, -46341],
            ),
            // sin(0.125 turn) = 0.70710678...
            (
                false,
                false,
                125000,
                [707106, 707107, 707106, 707107, 707107, 707107],
            ),
            // the sine is odd
            (
                false,
                false,
                -125000,
                [-707107, -707106, -707106, -707107, -707107, -707107],
            ),
            // cos(0.375 turn) = -0.70710678...
            (
                false,
                true,
                375000,
                [-707107, -707106, -707106, -707107, -707107, -707107],
            ),
            // sin(0.0625 turn) = 0.38268343...
            (
                false,
                false,
                62500,
                [382683, 382684, 382683, 382683, 382683, 382683],
            ),
            // cos(0.0625 turn) = 0.92387953...
            (
                false,
                true,
                62500,
                [923879, 923880, 923879, 923880, 923880, 923880],
            ),
            // sin(0.7 turn) = -0.95105651...
            (
                false,
                false,
                700000,
                [-951057, -951056, -951056, -951057, -951057, -951057],
            ),
            // cos(0.2 turn) = 0.30901699...
            (
                false,
                true,
                200000,
                [309016, 309017, 309016, 309017, 309017, 309017],
            ),
            // seven turns further
            (
                false,
                true,
                7200000,
                [309016, 309017, 309016, 309017, 309017, 309017],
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
        let mut raws = std::vec![0, 1, -1, 2, 1000, -1000, i32::MAX, i32::MIN];
        for _ in 0..200 {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            raws.push(x as i32 >> (x % i32::BITS as u64));
        }
        for raw in raws {
            for m in MODES {
                for f in [0, 1, 7, 16, 30] {
                    let want = (fx_sin_cos(raw, f, false, m), fx_sin_cos(raw, f, true, m));
                    assert_eq!(fx_sin_cos_pair(raw, f, m), want, "fx {f} {raw} {m:?}");
                }
                for d in [0, 1, 4, 9] {
                    let want = (dec_sin_cos(raw, d, false, m), dec_sin_cos(raw, d, true, m));
                    assert_eq!(dec_sin_cos_pair(raw, d, m), want, "dec {d} {raw} {m:?}");
                }
            }
        }
    }
}
