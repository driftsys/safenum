//! Degrees and radians: a product by `180 / pi` or by `pi / 180`, rounded
//! once.
//!
//! The factor is held as an integer `K = round(c * 2^s)`. The raw value is
//! multiplied by `K` exactly and the product is rounded at bit `s`. The
//! factor is irrational, so the exact product never falls on a rounding
//! boundary, and `s` is large enough for the error of `K` to stay below
//! the distance from the exact product to the nearest boundary, for every
//! raw value: the result is the correctly rounded one. See
//! `docs/math/angles.md` for the distances.
//!
//! The numbers below come from `checks/consts/gen.py`; `just consts-check`
//! compares this file with it.

use crate::Rounding;
use crate::convert::sat_i32;
use crate::int128::sat_i64;
use crate::wide::U128;

/// A factor `c` as `round(c * 2^88) = hi * 2^64 + lo`, with `hi < 2^30`.
#[derive(Clone, Copy)]
struct Factor {
    hi: u64,
    lo: u64,
}

/// A factor `c` as `round(c * 2^192)`, in four words from the lowest,
/// with `w3 < 2^6`.
#[derive(Clone, Copy)]
struct WideFactor {
    w0: u64,
    w1: u64,
    w2: u64,
    w3: u64,
}

/// `180 / pi * 2^88`, rounded.
const DEGREES: Factor = Factor {
    hi: 0x394bb834,
    lo: 0xc783ef70c2a5d4e0,
};
/// `pi / 180 * 2^88`, rounded.
const RADIANS: Factor = Factor {
    hi: 0x477d1,
    lo: 0xa894a74e45707630,
};
/// `180 / pi * 2^192`, rounded.
const DEGREES_WIDE: WideFactor = WideFactor {
    w0: 0x20a897df2fc0b733,
    w1: 0xa5d4dfd03495f5cd,
    w2: 0x4bb834c783ef70c2,
    w3: 0x39,
};
/// `pi / 180 * 2^192`, rounded.
const RADIANS_WIDE: WideFactor = WideFactor {
    w0: 0xc805bd77a80daf36,
    w1: 0x70762fb374a42e26,
    w2: 0x0477d1a894a74e45,
    w3: 0,
};

const LOW64: u128 = (1 << 64) - 1;

/// Does a magnitude with the fraction given by `half` (its first bit) and
/// `rest` (whether a bit below is set) take the next integer? `negative`
/// is the sign of the value and `odd` the parity of its integer part.
const fn rounds_away(mode: Rounding, negative: bool, half: bool, rest: bool, odd: bool) -> bool {
    if !half && !rest {
        return false;
    }
    match mode {
        Rounding::Floor => negative,
        Rounding::Ceil => !negative,
        Rounding::Trunc => false,
        Rounding::NearestTiesAway | Rounding::NearestTiesEven | Rounding::NearestTiesUp => {
            if !half {
                false
            } else if rest {
                true
            } else {
                match mode {
                    Rounding::NearestTiesAway => true,
                    Rounding::NearestTiesEven => odd,
                    _ => !negative,
                }
            }
        }
    }
}

/// `raw * K / 2^88` rounded per `mode`, in magnitude below `2^38`.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "mag <= 2^31 and hi < 2^30: the product is below 2^61, and the high word of mag * lo is below 2^31; q < 2^38, so q + 1 fits and has an opposite"
)]
const fn scale(raw: i32, k: Factor, mode: Rounding) -> i64 {
    let mag = raw.unsigned_abs() as u64;
    // mag * K = mid * 2^64 + low.lo.
    let low = U128::mul(mag, k.lo);
    let mid = mag * k.hi + low.hi;
    // The point is at bit 88, which is bit 24 of mid.
    let q = mid >> 24;
    let half = mid & (1 << 23) != 0;
    let rest = mid & ((1 << 23) - 1) != 0 || low.lo != 0;
    let away = rounds_away(mode, raw < 0, half, rest, q & 1 != 0);
    let out = (q + away as u64).cast_signed();
    if raw < 0 { -out } else { out }
}

/// `raw * K / 2^192` rounded per `mode`, in magnitude below `2^70`.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "mag <= 2^63 and each word is below 2^64: a product is at most 2^127 - 2^63, and the carry added to it is below 2^64; w3 < 2^6 keeps q below 2^70, so q + 1 fits and has an opposite"
)]
const fn scale_wide(raw: i64, k: WideFactor, mode: Rounding) -> i128 {
    let mag = raw.unsigned_abs() as u128;
    // One product per word, each taking the carry of the one below: t0,
    // t1 and t2 leave their low word to the fraction, and the last one is
    // the integer part.
    let t0 = mag * (k.w0 as u128);
    let t1 = mag * (k.w1 as u128) + (t0 >> 64);
    let t2 = mag * (k.w2 as u128) + (t1 >> 64);
    let q = mag * (k.w3 as u128) + (t2 >> 64);
    // The point is at bit 192: the fraction is the low words of t2, t1, t0.
    let half = t2 & (1 << 63) != 0;
    let rest = t2 & ((1 << 63) - 1) != 0 || t1 & LOW64 != 0 || t0 & LOW64 != 0;
    let away = rounds_away(mode, raw < 0, half, rest, q & 1 != 0);
    let out = (q + away as u128).cast_signed();
    if raw < 0 { -out } else { out }
}

/// `raw * 180 / pi`, correctly rounded per `mode`.
#[inline]
pub(crate) const fn degrees(raw: i32, mode: Rounding) -> i64 {
    scale(raw, DEGREES, mode)
}

/// `raw * pi / 180`, correctly rounded per `mode`. It is smaller than `raw`
/// in magnitude, so it fits.
#[inline]
pub(crate) const fn radians(raw: i32, mode: Rounding) -> i32 {
    // Never clamped: the result is below |raw| / 57 + 1.
    sat_i32(scale(raw, RADIANS, mode))
}

/// `raw * 180 / pi`, correctly rounded per `mode`.
#[inline]
pub(crate) const fn degrees_wide(raw: i64, mode: Rounding) -> i128 {
    scale_wide(raw, DEGREES_WIDE, mode)
}

/// `raw * pi / 180`, correctly rounded per `mode`. It is smaller than `raw`
/// in magnitude, so it fits.
#[inline]
pub(crate) const fn radians_wide(raw: i64, mode: Rounding) -> i64 {
    // Never clamped: the result is below |raw| / 57 + 1.
    sat_i64(scale_wide(raw, RADIANS_WIDE, mode))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::big::{Big, FRAC, degrees_ref, pi, radians_ref, recip_real, round_at, split_real};
    use Rounding::*;
    use core::cmp::Ordering;

    const MODES: [Rounding; 6] = [
        Floor,
        Ceil,
        Trunc,
        NearestTiesAway,
        NearestTiesEven,
        NearestTiesUp,
    ];

    /// The correctly rounded value of a signed real given by its magnitude.
    fn rounded(negative: bool, x: &Big, mode: Rounding) -> i128 {
        let (int, half, exact) = split_real(x);
        // No product of a non-zero value is an integer or a tie.
        assert!(exact == x.is_zero() && half != Ordering::Equal);
        let away = !exact
            && match mode {
                Floor => negative,
                Ceil => !negative,
                Trunc => false,
                _ => half == Ordering::Greater,
            };
        let mag = (int + away as u128) as i128;
        if negative { -mag } else { mag }
    }

    #[test]
    fn rounds_away_table() {
        // (negative, half, rest, odd), then one column per mode.
        let table = [
            ((false, false, false, false), [false; 6]),
            ((true, false, false, true), [false; 6]),
            (
                (false, false, true, false),
                [false, true, false, false, false, false],
            ),
            (
                (true, false, true, false),
                [true, false, false, false, false, false],
            ),
            (
                (false, true, true, false),
                [false, true, false, true, true, true],
            ),
            (
                (true, true, true, false),
                [true, false, false, true, true, true],
            ),
            // Ties: away, to even, up.
            (
                (false, true, false, false),
                [false, true, false, true, false, true],
            ),
            (
                (false, true, false, true),
                [false, true, false, true, true, true],
            ),
            (
                (true, true, false, false),
                [true, false, false, true, false, false],
            ),
            (
                (true, true, false, true),
                [true, false, false, true, true, false],
            ),
        ];
        for ((negative, half, rest, odd), want) in table {
            for (mode, w) in MODES.into_iter().zip(want) {
                assert_eq!(
                    rounds_away(mode, negative, half, rest, odd),
                    w,
                    "{mode:?} {negative} {half} {rest} {odd}"
                );
            }
        }
    }

    #[test]
    fn the_factors_are_the_rounded_constants() {
        let to_degrees = recip_real(&pi()).mul_u64(180);
        let to_radians = pi().div_u64(180);
        for (k, c) in [(DEGREES, &to_degrees), (RADIANS, &to_radians)] {
            assert_eq!((k.hi as u128) << 64 | k.lo as u128, round_at(c, 88));
            assert!(k.hi < 1 << 30);
        }
        for (k, c) in [(DEGREES_WIDE, &to_degrees), (RADIANS_WIDE, &to_radians)] {
            let exact = c.add(&Big::from_u64(1).shl(FRAC - 193)).shr(FRAC - 192);
            let words = Big(std::vec![k.w0, k.w1, k.w2]).add(&Big::from_u64(k.w3).shl(192));
            assert_eq!(words, exact);
            assert!(k.w3 < 1 << 6);
        }
    }

    #[test]
    fn degrees_table() {
        // Hand-computed: raw * 57.29577951308232..., one column per mode.
        let table: [(i32, [i64; 6]); 18] = [
            (0, [0; 6]),
            (1, [57, 58, 57, 57, 57, 57]),
            (-1, [-58, -57, -57, -57, -57, -57]),
            (2, [114, 115, 114, 115, 115, 115]),
            (-2, [-115, -114, -114, -115, -115, -115]),
            (3, [171, 172, 171, 172, 172, 172]),
            (100, [5729, 5730, 5729, 5730, 5730, 5730]),
            (-100, [-5730, -5729, -5729, -5730, -5730, -5730]),
            (180, [10313, 10314, 10313, 10313, 10313, 10313]),
            (-180, [-10314, -10313, -10313, -10313, -10313, -10313]),
            (
                31416,
                [1800004, 1800005, 1800004, 1800004, 1800004, 1800004],
            ),
            (
                1000000,
                [57295779, 57295780, 57295779, 57295780, 57295780, 57295780],
            ),
            (
                -1000000,
                [
                    -57295780, -57295779, -57295779, -57295780, -57295780, -57295780,
                ],
            ),
            // The product closest to a tie: 2^-32.1 above one.
            (
                196690291,
                [
                    11269523545,
                    11269523546,
                    11269523545,
                    11269523546,
                    11269523546,
                    11269523546,
                ],
            ),
            (
                -196690291,
                [
                    -11269523546,
                    -11269523545,
                    -11269523545,
                    -11269523546,
                    -11269523546,
                    -11269523546,
                ],
            ),
            (
                37480000,
                [
                    2147445816, 2147445817, 2147445816, 2147445816, 2147445816, 2147445816,
                ],
            ),
            (
                i32::MAX,
                [
                    123041749546,
                    123041749547,
                    123041749546,
                    123041749546,
                    123041749546,
                    123041749546,
                ],
            ),
            (
                i32::MIN,
                [
                    -123041749604,
                    -123041749603,
                    -123041749603,
                    -123041749604,
                    -123041749604,
                    -123041749604,
                ],
            ),
        ];
        for (raw, want) in table {
            for (mode, w) in MODES.into_iter().zip(want) {
                assert_eq!(degrees(raw, mode), w, "{raw} {mode:?}");
                assert_eq!(
                    degrees_wide(raw as i64, mode),
                    w as i128,
                    "wide {raw} {mode:?}"
                );
            }
        }
    }

    #[test]
    fn radians_table() {
        // Hand-computed: raw * 0.017453292519943295..., one column per mode.
        let table: [(i32, [i32; 6]); 17] = [
            (0, [0; 6]),
            (1, [0, 1, 0, 0, 0, 0]),
            (-1, [-1, 0, 0, 0, 0, 0]),
            (2, [0, 1, 0, 0, 0, 0]),
            (-2, [-1, 0, 0, 0, 0, 0]),
            (100, [1, 2, 1, 2, 2, 2]),
            (-100, [-2, -1, -1, -2, -2, -2]),
            (180, [3, 4, 3, 3, 3, 3]),
            (-180, [-4, -3, -3, -3, -3, -3]),
            (31416, [548, 549, 548, 548, 548, 548]),
            (1000000, [17453, 17454, 17453, 17453, 17453, 17453]),
            (-1000000, [-17454, -17453, -17453, -17453, -17453, -17453]),
            (
                196690291,
                [3432893, 3432894, 3432893, 3432893, 3432893, 3432893],
            ),
            // The product closest to a tie: 2^-35.4 below one.
            (
                602268683,
                [10511571, 10511572, 10511571, 10511571, 10511571, 10511571],
            ),
            (
                -602268683,
                [
                    -10511572, -10511571, -10511571, -10511571, -10511571, -10511571,
                ],
            ),
            (
                i32::MAX,
                [37480660, 37480661, 37480660, 37480660, 37480660, 37480660],
            ),
            (
                i32::MIN,
                [
                    -37480661, -37480660, -37480660, -37480660, -37480660, -37480660,
                ],
            ),
        ];
        for (raw, want) in table {
            for (mode, w) in MODES.into_iter().zip(want) {
                assert_eq!(radians(raw, mode), w, "{raw} {mode:?}");
                assert_eq!(
                    radians_wide(raw as i64, mode),
                    w as i64,
                    "wide {raw} {mode:?}"
                );
            }
        }
    }

    #[test]
    fn wide_table() {
        // Hand-computed, one column per mode: the products closest to a
        // tie (2^-65.6 above one for the degrees, 2^-64.7 below one for
        // the radians) and the ends of the range.
        let table: [(i64, [i128; 6], [i64; 6]); 6] = [
            (
                3601063869239097697,
                [
                    206325761464450447461,
                    206325761464450447462,
                    206325761464450447461,
                    206325761464450447462,
                    206325761464450447462,
                    206325761464450447462,
                ],
                [
                    62850421092828806,
                    62850421092828807,
                    62850421092828806,
                    62850421092828806,
                    62850421092828806,
                    62850421092828806,
                ],
            ),
            (
                -3601063869239097697,
                [
                    -206325761464450447462,
                    -206325761464450447461,
                    -206325761464450447461,
                    -206325761464450447462,
                    -206325761464450447462,
                    -206325761464450447462,
                ],
                [
                    -62850421092828807,
                    -62850421092828806,
                    -62850421092828806,
                    -62850421092828806,
                    -62850421092828806,
                    -62850421092828806,
                ],
            ),
            (
                3211789439615476321,
                [
                    184021979574654556113,
                    184021979574654556114,
                    184021979574654556113,
                    184021979574654556113,
                    184021979574654556113,
                    184021979574654556113,
                ],
                [
                    56056300602073662,
                    56056300602073663,
                    56056300602073662,
                    56056300602073662,
                    56056300602073662,
                    56056300602073662,
                ],
            ),
            (
                -3211789439615476321,
                [
                    -184021979574654556114,
                    -184021979574654556113,
                    -184021979574654556113,
                    -184021979574654556113,
                    -184021979574654556113,
                    -184021979574654556113,
                ],
                [
                    -56056300602073663,
                    -56056300602073662,
                    -56056300602073662,
                    -56056300602073662,
                    -56056300602073662,
                    -56056300602073662,
                ],
            ),
            (
                i64::MAX,
                [
                    528460290590760220712,
                    528460290590760220713,
                    528460290590760220712,
                    528460290590760220712,
                    528460290590760220712,
                    528460290590760220712,
                ],
                [
                    160978210179491618,
                    160978210179491619,
                    160978210179491618,
                    160978210179491619,
                    160978210179491619,
                    160978210179491619,
                ],
            ),
            (
                i64::MIN,
                [
                    -528460290590760220770,
                    -528460290590760220769,
                    -528460290590760220769,
                    -528460290590760220769,
                    -528460290590760220769,
                    -528460290590760220769,
                ],
                [
                    -160978210179491619,
                    -160978210179491618,
                    -160978210179491618,
                    -160978210179491619,
                    -160978210179491619,
                    -160978210179491619,
                ],
            ),
        ];
        for (raw, deg, rad) in table {
            for ((mode, d), r) in MODES.into_iter().zip(deg).zip(rad) {
                assert_eq!(degrees_wide(raw, mode), d, "degrees {raw} {mode:?}");
                assert_eq!(radians_wide(raw, mode), r, "radians {raw} {mode:?}");
            }
        }
    }

    /// Raw values of every size: each bit length, its neighbours, and a
    /// pseudo-random walk.
    fn raws() -> std::vec::Vec<i64> {
        let mut out = std::vec![0];
        let mut x = 0x9e37_79b9_7f4a_7c15u64;
        for bit in 0..64 {
            let top = 1u64 << bit;
            for _ in 0..40 {
                x = x
                    .wrapping_mul(6364136223846793005)
                    .wrapping_add(1442695040888963407);
                out.push((top | (x >> (63 - bit))) as i64);
            }
            out.extend([
                (top as i64).wrapping_sub(1),
                top as i64,
                (top as i64).wrapping_add(1),
            ]);
        }
        let negated: std::vec::Vec<i64> = out.iter().map(|r| r.wrapping_neg()).collect();
        out.extend(negated);
        out
    }

    #[test]
    fn every_size_is_correctly_rounded() {
        for raw in raws() {
            let (neg, mag) = (raw < 0, raw.unsigned_abs());
            for mode in MODES {
                assert_eq!(
                    degrees_wide(raw, mode),
                    rounded(neg, &degrees_ref(mag), mode),
                    "degrees {raw} {mode:?}"
                );
                assert_eq!(
                    radians_wide(raw, mode) as i128,
                    rounded(neg, &radians_ref(mag), mode),
                    "radians {raw} {mode:?}"
                );
            }
            let narrow = raw as i32;
            let (neg, mag) = (narrow < 0, narrow.unsigned_abs() as u64);
            for mode in MODES {
                assert_eq!(
                    degrees(narrow, mode) as i128,
                    rounded(neg, &degrees_ref(mag), mode),
                    "degrees {narrow} {mode:?}"
                );
                assert_eq!(
                    radians(narrow, mode) as i128,
                    rounded(neg, &radians_ref(mag), mode),
                    "radians {narrow} {mode:?}"
                );
            }
        }
    }
}
