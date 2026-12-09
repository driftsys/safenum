use crate::Rounding;

/// Saturate an `i64` into the `i32` range.
#[inline]
pub(crate) const fn sat_i32(x: i64) -> i32 {
    if x > i32::MAX as i64 {
        i32::MAX
    } else if x < i32::MIN as i64 {
        i32::MIN
    } else {
        x as i32
    }
}

/// Does `x` fit in an `i32`?
#[inline]
pub(crate) const fn fits_i32(x: i64) -> bool {
    x >= i32::MIN as i64 && x <= i32::MAX as i64
}

/// Divide `num` by `den`, rounding the exact quotient according to `mode`.
///
/// Returns `None` only when no `i64` answer exists: `den == 0`, or
/// `i64::MIN / -1` (whose quotient is `2^63`). Otherwise the result is the
/// exact rational `num / den` rounded by `mode`, for every sign combination,
/// with no intermediate overflow.
///
/// ```
/// use safenum::{Rounding, div_round};
/// assert_eq!(div_round(-5, 2, Rounding::Floor), Some(-3));
/// assert_eq!(div_round(-5, 2, Rounding::NearestTiesEven), Some(-2));
/// assert_eq!(div_round(5, 0, Rounding::Trunc), None);
/// ```
#[inline]
pub const fn div_round(num: i64, den: i64, mode: Rounding) -> Option<i64> {
    if den > 0 {
        Some(div_round_pos(num, den, mode))
    } else if den == 0 {
        None
    } else {
        div_round_neg(num, den, mode)
    }
}

/// [`div_round`] for a divisor known to be positive. Precondition: `d > 0`.
///
/// One division. The checked forms compile to the same test of the divisor
/// as `/` and `%` do, but leave no panic path where the compiler cannot see
/// that `d > 0`; with a constant `d` the test disappears.
#[inline]
pub(crate) const fn div_round_pos(n: i64, d: i64, mode: Rounding) -> i64 {
    // d > 0, so neither the quotient nor the remainder can fail. The pair
    // compiles to one division (and stays cheap for the model checker,
    // unlike n - t * d). The early return is unreachable.
    let (Some(t), Some(rem)) = (n.checked_div(d), n.checked_rem(d)) else {
        return 0;
    };
    // t is the truncated quotient; rem has the sign of n, and |rem| < d.
    if rem == 0 {
        return t;
    }
    // Floor quotient q and remainder r in (0, d). rem != 0 implies d >= 2,
    // so |t| <= 2^62 and neither t - 1 nor q + 1 can overflow.
    let (q, r) = if rem.is_negative() {
        (t - 1, rem + d)
    } else {
        (t, rem)
    };
    match mode {
        Rounding::Floor => q,
        Rounding::Ceil => q + 1,
        Rounding::Trunc => t,
        Rounding::NearestTiesAway | Rounding::NearestTiesEven | Rounding::NearestTiesUp => {
            let rest = d - r; // in (0, d); avoids the overflow of 2 * r
            if r < rest {
                q
            } else if r > rest {
                q + 1
            } else {
                round_tie(n, q, mode)
            }
        }
    }
}

/// `n / d` for a divisor the caller knows is not zero. Written with the
/// checked quotient so that no panic path is compiled where the compiler
/// cannot see that `d != 0`; the zero it would then return is unreachable.
#[inline]
pub(crate) const fn div_nz(n: u64, d: u64) -> u64 {
    match n.checked_div(d) {
        Some(q) => q,
        None => 0,
    }
}

/// [`div_round`] for a negative divisor. Precondition: `den < 0`.
///
/// Works on unsigned magnitudes, so `i64::MIN` needs no special case as a
/// dividend or as a divisor.
const fn div_round_neg(num: i64, den: i64, mode: Rounding) -> Option<i64> {
    // den < 0: the quotient is negative exactly when num is positive.
    let negative = num.is_positive();
    let (un, ud) = (num.unsigned_abs(), den.unsigned_abs());
    // ud >= 1: the early return is unreachable.
    let (Some(q), Some(r)) = (un.checked_div(ud), un.checked_rem(ud)) else {
        return None;
    };
    // Magnitude of the rounded quotient. q <= 2^63, and q + 1 is only
    // taken when r != 0, which implies ud >= 2 and q <= 2^62.
    let mag = if r == 0 {
        q
    } else {
        let up = match mode {
            // Rounding the magnitude up moves away from zero.
            Rounding::Floor => negative,
            Rounding::Ceil => !negative,
            Rounding::Trunc => false,
            Rounding::NearestTiesAway | Rounding::NearestTiesEven | Rounding::NearestTiesUp => {
                let rest = ud - r; // in (0, ud); avoids 2 * r
                if r > rest {
                    true
                } else if r < rest {
                    false
                } else {
                    match mode {
                        Rounding::NearestTiesAway => true,
                        Rounding::NearestTiesUp => !negative,
                        _ => q & 1 != 0,
                    }
                }
            }
        };
        if up { q + 1 } else { q }
    };
    if negative {
        // mag <= 2^63: 0 - mag is representable.
        0i64.checked_sub_unsigned(mag)
    } else if mag <= i64::MAX as u64 {
        Some(mag as i64)
    } else {
        None // i64::MIN / -1
    }
}

/// `round(n / 2^k, mode)` with shifts only: [`div_round`] for a power-of-two
/// divisor. Precondition: `k <= 62`.
#[inline]
pub(crate) const fn shr_round(n: i64, k: u32, mode: Rounding) -> i64 {
    if k == 0 {
        return n;
    }
    let q = n >> k; // arithmetic shift: floor quotient
    let r = n & ((1i64 << k) - 1); // remainder in [0, 2^k)
    if r == 0 {
        return q;
    }
    // k >= 1, so |q| <= 2^62 and q + 1 cannot overflow.
    let half = 1i64 << (k - 1);
    match mode {
        Rounding::Floor => q,
        Rounding::Ceil => q + 1,
        Rounding::Trunc => {
            if n.is_negative() {
                q + 1
            } else {
                q
            }
        }
        Rounding::NearestTiesAway | Rounding::NearestTiesEven | Rounding::NearestTiesUp => {
            if r < half {
                q
            } else if r > half {
                q + 1
            } else {
                round_tie(n, q, mode)
            }
        }
    }
}

/// Resolve an exact tie between the floor quotient `q` and `q + 1`, for a
/// dividend `n` (the divisor is positive, so `n` carries the sign).
#[inline]
const fn round_tie(n: i64, q: i64, mode: Rounding) -> i64 {
    let up = match mode {
        // Away from zero: up for a positive value, down (q) for a negative.
        Rounding::NearestTiesAway => n >= 0,
        // Towards positive infinity: always the upper neighbour.
        Rounding::NearestTiesUp => true,
        // To even. Unreachable for the directed modes.
        _ => q & 1 != 0,
    };
    if up { q + 1 } else { q }
}

/// Integer square root with remainder: the largest `q` with `q * q <= n`,
/// and `n - q * q` (which is at most `2 * q`).
///
/// Digit-by-digit method: 32 iterations whatever `n`, no division and no
/// multiplication.
pub(crate) const fn isqrt_rem(n: u64) -> (u64, u64) {
    let mut rem = n;
    let mut q = 0u64;
    let mut bit = 1u64 << 62;
    while bit != 0 {
        let t = q + bit;
        q >>= 1;
        if rem >= t {
            rem -= t;
            q += bit;
        }
        bit >>= 2;
    }
    (q, rem)
}

/// The square root of `n`, rounded per `mode`.
///
/// With `q = floor(sqrt(n))` and `rem = n - q^2`: the root is exact when
/// `rem == 0`, and above the midpoint `q + 1/2` exactly when `rem > q`
/// (`(q + 1/2)^2 = q^2 + q + 1/4` and `n` is an integer). The root of an
/// integer is never exactly on a midpoint, so the three nearest modes agree.
/// The result is at most `2^32`.
pub(crate) const fn sqrt_round(n: u64, mode: Rounding) -> u64 {
    let (q, rem) = isqrt_rem(n);
    let up = match mode {
        Rounding::Floor | Rounding::Trunc => false,
        Rounding::Ceil => rem != 0,
        Rounding::NearestTiesAway | Rounding::NearestTiesEven | Rounding::NearestTiesUp => rem > q,
    };
    q + up as u64
}

/// `xs[i]`, or `None` out of bounds: checked indexing usable in `const fn`.
pub(crate) const fn at<T: Copy>(xs: &[T], i: usize) -> Option<T> {
    match xs.split_at_checked(i) {
        Some((_, [v, ..])) => Some(*v),
        _ => None,
    }
}

/// Linear interpolation between two raw values: `y0 + (y1 - y0) * num / den`,
/// rounded per `mode`. Precondition: `0 < den` and `num <= den`.
///
/// The result is the exact interpolated value rounded once: `mode` applies
/// to the value itself, not to the step from `y0`. It lies between `y0` and
/// `y1`, so it always fits.
///
/// The product `|y1 - y0| * num` is below `2^64` and is held unsigned.
pub(crate) const fn interp_round(y0: i32, y1: i32, num: u32, den: u32, mode: Rounding) -> i32 {
    let dy = y1 as i64 - y0 as i64;
    let den = den as u64;
    let m = dy.unsigned_abs() * num as u64;
    // den > 0: the early return is unreachable.
    let (Some(q), Some(r)) = (m.checked_div(den), m.checked_rem(den)) else {
        return y0;
    };
    // The exact value is base + rem / den with 0 <= rem < den: for a falling
    // slope the floor of -m / den is -q - 1 when r != 0, and rem = den - r.
    let (base, rem) = if dy >= 0 || r == 0 {
        (y0 as i64 + if dy >= 0 { q as i64 } else { -(q as i64) }, r)
    } else {
        (y0 as i64 - q as i64 - 1, den - r)
    };
    if rem == 0 {
        return base as i32;
    }
    // rem < den < 2^32: 2 * rem cannot overflow.
    let up = match mode {
        Rounding::Floor => false,
        Rounding::Ceil => true,
        // Towards zero: up exactly when the value is negative.
        Rounding::Trunc => base < 0,
        Rounding::NearestTiesAway | Rounding::NearestTiesEven | Rounding::NearestTiesUp => {
            if 2 * rem > den {
                true
            } else if 2 * rem < den {
                false
            } else {
                match mode {
                    Rounding::NearestTiesAway => base >= 0,
                    Rounding::NearestTiesUp => true,
                    _ => base & 1 != 0,
                }
            }
        }
    };
    (base + up as i64) as i32
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Rounding::{Ceil, Floor, NearestTiesAway, NearestTiesEven, NearestTiesUp, Trunc};

    const MODES: [Rounding; 6] = [
        Floor,
        Ceil,
        Trunc,
        NearestTiesAway,
        NearestTiesEven,
        NearestTiesUp,
    ];

    /// One row: operands, then the expected quotient for each of `MODES`.
    type Row = (i64, i64, [i64; 6]);

    fn check(table: &[Row]) {
        for &(n, d, want) in table {
            for (mode, want) in MODES.into_iter().zip(want) {
                assert_eq!(div_round(n, d, mode), Some(want), "{n} / {d} {mode:?}");
            }
        }
    }

    #[test]
    fn isqrt_rem_table() {
        for (n, q, rem) in [
            (0u64, 0u64, 0u64),
            (1, 1, 0),
            (2, 1, 1),
            (3, 1, 2),
            (4, 2, 0),
            (8, 2, 4),
            (9, 3, 0),
            (99, 9, 18),
            (100, 10, 0),
            (1 << 62, 1 << 31, 0),
            ((1 << 62) - 1, (1 << 31) - 1, (1 << 32) - 2),
            (u64::MAX, u32::MAX as u64, 2 * u32::MAX as u64),
        ] {
            assert_eq!(isqrt_rem(n), (q, rem), "{n}");
        }
    }

    /// Every n below 2^16 against the definition.
    #[test]
    fn isqrt_rem_small() {
        for n in 0u64..1 << 16 {
            let (q, rem) = isqrt_rem(n);
            assert!(q * q <= n && n < (q + 1) * (q + 1), "{n}");
            assert_eq!(rem, n - q * q, "{n}");
        }
    }

    /// Windows around the powers of two the radicand can reach, up to
    /// `u64::MAX`, checked in 128 bits.
    #[test]
    fn isqrt_rem_large() {
        let centres = [
            1u64 << 61,
            1 << 62,
            (1 << 62) + (1 << 60),
            1 << 63,
            u64::MAX - 5_000,
        ];
        for c in centres {
            for n in c - 5_000..=c.saturating_add(5_000) {
                let (q, rem) = isqrt_rem(n);
                let (q, rem, n) = (q as u128, rem as u128, n as u128);
                assert!(q * q <= n && n < (q + 1) * (q + 1), "{n}");
                assert_eq!(rem, n - q * q, "{n}");
            }
        }
    }

    #[test]
    fn sqrt_round_table() {
        // Columns follow MODES: Floor, Ceil, Trunc, then the nearest modes.
        for (n, want) in [
            (0u64, [0u64, 0, 0, 0, 0, 0]),
            (1, [1, 1, 1, 1, 1, 1]),
            // sqrt(2) = 1.41: below the midpoint.
            (2, [1, 2, 1, 1, 1, 1]),
            // sqrt(3) = 1.73: above the midpoint.
            (3, [1, 2, 1, 2, 2, 2]),
            (4, [2, 2, 2, 2, 2, 2]),
            // 2.5^2 = 6.25: 6 is just below the midpoint, 7 just above.
            (6, [2, 3, 2, 2, 2, 2]),
            (7, [2, 3, 2, 3, 3, 3]),
            // 99.5^2 = 9900.25.
            (9900, [99, 100, 99, 99, 99, 99]),
            (9901, [99, 100, 99, 100, 100, 100]),
            (
                u64::MAX,
                [
                    u32::MAX as u64,
                    1 << 32,
                    u32::MAX as u64,
                    1 << 32,
                    1 << 32,
                    1 << 32,
                ],
            ),
        ] {
            for (mode, want) in MODES.into_iter().zip(want) {
                assert_eq!(sqrt_round(n, mode), want, "{n} {mode:?}");
            }
        }
    }

    #[test]
    fn interp_round_table() {
        // Columns follow MODES: Floor, Ceil, Trunc, TiesAway, TiesEven, TiesUp.
        for (y0, y1, num, den, want) in [
            // Ends and exact points.
            (10, 20, 0, 4, [10, 10, 10, 10, 10, 10]),
            (10, 20, 4, 4, [20, 20, 20, 20, 20, 20]),
            (10, 20, 2, 4, [15, 15, 15, 15, 15, 15]),
            (20, 10, 2, 4, [15, 15, 15, 15, 15, 15]),
            (7, 7, 3, 8, [7, 7, 7, 7, 7, 7]),
            // 10.25 and 10.75, rising and falling.
            (10, 11, 1, 4, [10, 11, 10, 10, 10, 10]),
            (10, 11, 3, 4, [10, 11, 10, 11, 11, 11]),
            (11, 10, 1, 4, [10, 11, 10, 11, 11, 11]),
            (11, 10, 3, 4, [10, 11, 10, 10, 10, 10]),
            // Ties at 10.5 and 11.5, rising and falling.
            (10, 11, 1, 2, [10, 11, 10, 11, 10, 11]),
            (10, 13, 1, 2, [11, 12, 11, 12, 12, 12]),
            (11, 10, 1, 2, [10, 11, 10, 11, 10, 11]),
            (13, 10, 1, 2, [11, 12, 11, 12, 12, 12]),
            // Negative values: -10.5, -10.25, -10.75, and ties -11.5, -0.5, 0.5.
            (-11, -10, 1, 2, [-11, -10, -10, -11, -10, -10]),
            (-11, -10, 1, 4, [-11, -10, -10, -11, -11, -11]),
            (-10, -11, 1, 4, [-11, -10, -10, -10, -10, -10]),
            (-10, -11, 3, 4, [-11, -10, -10, -11, -11, -11]),
            (-10, -13, 1, 2, [-12, -11, -11, -12, -12, -11]),
            (-1, 0, 1, 2, [-1, 0, 0, -1, 0, 0]),
            (1, 0, 1, 2, [0, 1, 0, 1, 0, 1]),
            (-1, 1, 1, 4, [-1, 0, 0, -1, 0, 0]),
            (1, -1, 1, 4, [0, 1, 0, 1, 0, 1]),
            // Denominator 2^32 - 1 with remainders around 2^31: just below 1,
            // just above 1.5, just above and just below 0.5.
            (0, 1, u32::MAX - 1, u32::MAX, [0, 1, 0, 1, 1, 1]),
            (0, 3, 0x8000_0000, u32::MAX, [1, 2, 1, 2, 2, 2]),
            (0, 1, 0x8000_0000, u32::MAX, [0, 1, 0, 1, 1, 1]),
            (0, 1, 0x7fff_ffff, u32::MAX, [0, 1, 0, 0, 0, 0]),
            (0, -1, 0x8000_0000, u32::MAX, [-1, 0, 0, -1, -1, -1]),
            // The widest slope, both directions.
            (
                i32::MIN,
                i32::MAX,
                1,
                3,
                [
                    -715_827_883,
                    -715_827_883,
                    -715_827_883,
                    -715_827_883,
                    -715_827_883,
                    -715_827_883,
                ],
            ),
            (
                i32::MIN,
                i32::MAX,
                u32::MAX,
                u32::MAX,
                [i32::MAX, i32::MAX, i32::MAX, i32::MAX, i32::MAX, i32::MAX],
            ),
            (
                i32::MAX,
                i32::MIN,
                u32::MAX,
                u32::MAX,
                [i32::MIN, i32::MIN, i32::MIN, i32::MIN, i32::MIN, i32::MIN],
            ),
            (
                i32::MAX,
                i32::MIN,
                u32::MAX - 1,
                u32::MAX,
                [
                    -2_147_483_647,
                    -2_147_483_647,
                    -2_147_483_647,
                    -2_147_483_647,
                    -2_147_483_647,
                    -2_147_483_647,
                ],
            ),
            (i32::MIN, i32::MAX, 1, 2, [-1, 0, 0, -1, 0, 0]),
            (i32::MAX, i32::MIN, 1, 2, [-1, 0, 0, -1, 0, 0]),
            (
                i32::MIN,
                i32::MAX,
                u32::MAX - 1,
                u32::MAX,
                [
                    2_147_483_646,
                    2_147_483_646,
                    2_147_483_646,
                    2_147_483_646,
                    2_147_483_646,
                    2_147_483_646,
                ],
            ),
            (
                i32::MAX,
                i32::MIN,
                1,
                u32::MAX,
                [
                    2_147_483_646,
                    2_147_483_646,
                    2_147_483_646,
                    2_147_483_646,
                    2_147_483_646,
                    2_147_483_646,
                ],
            ),
            (
                i32::MAX,
                i32::MIN,
                2,
                3,
                [
                    -715_827_883,
                    -715_827_883,
                    -715_827_883,
                    -715_827_883,
                    -715_827_883,
                    -715_827_883,
                ],
            ),
            (
                0,
                i32::MIN,
                1,
                3,
                [
                    -715_827_883,
                    -715_827_882,
                    -715_827_882,
                    -715_827_883,
                    -715_827_883,
                    -715_827_883,
                ],
            ),
            (
                0,
                i32::MAX,
                2,
                3,
                [
                    1_431_655_764,
                    1_431_655_765,
                    1_431_655_764,
                    1_431_655_765,
                    1_431_655_765,
                    1_431_655_765,
                ],
            ),
        ] {
            for (mode, want) in MODES.into_iter().zip(want) {
                assert_eq!(
                    interp_round(y0, y1, num, den, mode),
                    want,
                    "{y0} {y1} {num}/{den} {mode:?}"
                );
            }
        }
    }

    #[test]
    fn div_nz_values() {
        assert_eq!(div_nz(0, 1), 0);
        assert_eq!(div_nz(7, 1), 7);
        assert_eq!(div_nz(7, 2), 3);
        assert_eq!(div_nz(7, 7), 1);
        assert_eq!(div_nz(7, 8), 0);
        assert_eq!(div_nz(u64::MAX, 1), u64::MAX);
        assert_eq!(div_nz(u64::MAX, u64::MAX), 1);
        assert_eq!(div_nz(u64::MAX, 3), 0x5555_5555_5555_5555);
        // Outside the precondition: zero, not a panic.
        assert_eq!(div_nz(7, 0), 0);
    }

    #[test]
    fn at_bounds() {
        let xs = [7, 8, 9];
        assert_eq!(at(&xs, 0), Some(7));
        assert_eq!(at(&xs, 1), Some(8));
        assert_eq!(at(&xs, 2), Some(9));
        assert_eq!(at(&xs, 3), None);
        assert_eq!(at(&xs, usize::MAX), None);
        assert_eq!(at::<i32>(&[], 0), None);
    }

    #[test]
    fn sat_i32_edges() {
        assert_eq!(sat_i32(0), 0);
        assert_eq!(sat_i32(-1), -1);
        assert_eq!(sat_i32(i32::MAX as i64), i32::MAX);
        assert_eq!(sat_i32(i32::MAX as i64 + 1), i32::MAX);
        assert_eq!(sat_i32(i32::MIN as i64), i32::MIN);
        assert_eq!(sat_i32(i32::MIN as i64 - 1), i32::MIN);
        assert_eq!(sat_i32(i64::MAX), i32::MAX);
        assert_eq!(sat_i32(i64::MIN), i32::MIN);
    }

    #[test]
    fn fits_i32_edges() {
        assert!(fits_i32(0));
        assert!(fits_i32(i32::MAX as i64));
        assert!(fits_i32(i32::MIN as i64));
        assert!(!fits_i32(i32::MAX as i64 + 1));
        assert!(!fits_i32(i32::MIN as i64 - 1));
        assert!(!fits_i32(i64::MAX));
        assert!(!fits_i32(i64::MIN));
    }

    /// Every sign combination and every position relative to a tie.
    /// Columns: Floor, Ceil, Trunc, TiesAway, TiesEven, TiesUp.
    #[test]
    fn div_round_table() {
        check(&[
            // Positive divisor, quarters.
            (0, 4, [0, 0, 0, 0, 0, 0]),
            (1, 4, [0, 1, 0, 0, 0, 0]),
            (2, 4, [0, 1, 0, 1, 0, 1]),
            (3, 4, [0, 1, 0, 1, 1, 1]),
            (4, 4, [1, 1, 1, 1, 1, 1]),
            (5, 4, [1, 2, 1, 1, 1, 1]),
            (6, 4, [1, 2, 1, 2, 2, 2]),
            (7, 4, [1, 2, 1, 2, 2, 2]),
            (10, 4, [2, 3, 2, 3, 2, 3]),
            (-1, 4, [-1, 0, 0, 0, 0, 0]),
            (-2, 4, [-1, 0, 0, -1, 0, 0]),
            (-3, 4, [-1, 0, 0, -1, -1, -1]),
            (-4, 4, [-1, -1, -1, -1, -1, -1]),
            (-5, 4, [-2, -1, -1, -1, -1, -1]),
            (-6, 4, [-2, -1, -1, -2, -2, -1]),
            (-10, 4, [-3, -2, -2, -3, -2, -2]),
            // Negative divisor.
            (2, -4, [-1, 0, 0, -1, 0, 0]),
            (6, -4, [-2, -1, -1, -2, -2, -1]),
            (7, -4, [-2, -1, -1, -2, -2, -2]),
            (-2, -4, [0, 1, 0, 1, 0, 1]),
            (-6, -4, [1, 2, 1, 2, 2, 2]),
            (-7, -4, [1, 2, 1, 2, 2, 2]),
            (0, -4, [0, 0, 0, 0, 0, 0]),
            // Divisor of magnitude one.
            (7, 1, [7, 7, 7, 7, 7, 7]),
            (-7, 1, [-7, -7, -7, -7, -7, -7]),
            (7, -1, [-7, -7, -7, -7, -7, -7]),
            (-7, -1, [7, 7, 7, 7, 7, 7]),
            // Odd divisor: no tie exists.
            (1, 3, [0, 1, 0, 0, 0, 0]),
            (2, 3, [0, 1, 0, 1, 1, 1]),
            (-1, 3, [-1, 0, 0, 0, 0, 0]),
            (-2, 3, [-1, 0, 0, -1, -1, -1]),
            (1, -3, [-1, 0, 0, 0, 0, 0]),
            (-2, -3, [0, 1, 0, 1, 1, 1]),
        ]);
    }

    /// `None` only when no i64 answer exists.
    #[test]
    fn div_round_undefined() {
        for mode in MODES {
            assert_eq!(div_round(0, 0, mode), None);
            assert_eq!(div_round(5, 0, mode), None);
            assert_eq!(div_round(i64::MIN, 0, mode), None);
            assert_eq!(div_round(i64::MIN, -1, mode), None);
        }
    }

    #[test]
    fn div_round_extremes() {
        const MAX: i64 = i64::MAX;
        const MIN: i64 = i64::MIN;
        const P62: i64 = 1 << 62;
        // MAX = 2 * (2^62 - 1) + 1, so MAX / 2 is a tie above an odd floor.
        let half = MAX / 2;
        check(&[
            (MAX, 2, [half, half + 1, half, half + 1, half + 1, half + 1]),
            (MIN, 2, [-P62; 6]),
            (MIN, 1, [MIN; 6]),
            (MAX, 1, [MAX; 6]),
            (MAX, -1, [-MAX; 6]),
            (MAX, MAX, [1; 6]),
            (MIN, MIN, [1; 6]),
            (0, MIN, [0; 6]),
            (MIN, -2, [P62; 6]),
            // Just below one.
            (MAX - 1, MAX, [0, 1, 0, 1, 1, 1]),
            // MIN / MAX = -1.0000000000000000001...
            (MIN, MAX, [-2, -1, -1, -1, -1, -1]),
            // 2^63 / 3 = 3074457345618258602.67
            (
                MIN,
                -3,
                [
                    3_074_457_345_618_258_602,
                    3_074_457_345_618_258_603,
                    3_074_457_345_618_258_602,
                    3_074_457_345_618_258_603,
                    3_074_457_345_618_258_603,
                    3_074_457_345_618_258_603,
                ],
            ),
            // Divisor MIN: the quotient lies in (-1, 1].
            (1, MIN, [-1, 0, 0, 0, 0, 0]),
            (-1, MIN, [0, 1, 0, 0, 0, 0]),
            (MAX, MIN, [-1, 0, 0, -1, -1, -1]),
            (P62, MIN, [-1, 0, 0, -1, 0, 0]), // exactly -0.5
            (-P62, MIN, [0, 1, 0, 1, 0, 1]),  // exactly +0.5
            (P62 + 1, MIN, [-1, 0, 0, -1, -1, -1]),
            (P62 - 1, MIN, [-1, 0, 0, 0, 0, 0]),
            // Remainder just below and just above half of a huge odd divisor.
            (half, MAX, [0, 1, 0, 0, 0, 0]),
            (half + 1, MAX, [0, 1, 0, 1, 1, 1]),
            (-half, MAX, [-1, 0, 0, 0, 0, 0]),
            (-half - 1, MAX, [-1, 0, 0, -1, -1, -1]),
        ]);
    }

    /// The signed and the unsigned kernel agree: n / d = (-n) / (-d).
    #[test]
    fn div_round_sign_symmetry() {
        for n in -60i64..=60 {
            for d in 1i64..=13 {
                for mode in MODES {
                    let pos = div_round(n, d, mode);
                    assert_eq!(pos, Some(div_round_pos(n, d, mode)));
                    assert_eq!(div_round(-n, -d, mode), pos, "{n} / {d} {mode:?}");
                }
            }
        }
    }

    /// shr_round agrees with div_round on every shift and around every tie.
    #[test]
    fn shr_round_matches_div_round() {
        for k in 0..=62u32 {
            let d = 1i64 << k;
            let half = d / 2;
            let base = [
                0,
                1,
                -1,
                half,
                -half,
                half + 1,
                half - 1,
                -half - 1,
                -half + 1,
                d,
            ];
            let probes = base
                .into_iter()
                .flat_map(|b| [1i64, 3, -3, 5].map(|m| b.wrapping_mul(m)));
            for n in probes.chain([i64::MAX, i64::MIN, i64::MAX - 1, i64::MIN + 1]) {
                for mode in MODES {
                    assert_eq!(
                        Some(shr_round(n, k, mode)),
                        div_round(n, d, mode),
                        "{n} >> {k} {mode:?}"
                    );
                }
            }
        }
    }

    /// n / 4 by shifting. Columns: Floor, Ceil, Trunc, TiesAway, TiesEven,
    /// TiesUp.
    #[test]
    fn shr_round_table() {
        let table: [(i64, [i64; 6]); 12] = [
            (1, [0, 1, 0, 0, 0, 0]),
            (2, [0, 1, 0, 1, 0, 1]),
            (3, [0, 1, 0, 1, 1, 1]),
            (6, [1, 2, 1, 2, 2, 2]),
            (8, [2, 2, 2, 2, 2, 2]),
            (10, [2, 3, 2, 3, 2, 3]),
            (-1, [-1, 0, 0, 0, 0, 0]),
            (-2, [-1, 0, 0, -1, 0, 0]),
            (-3, [-1, 0, 0, -1, -1, -1]),
            (-6, [-2, -1, -1, -2, -2, -1]),
            (-8, [-2, -2, -2, -2, -2, -2]),
            (-10, [-3, -2, -2, -3, -2, -2]),
        ];
        for (n, want) in table {
            for (mode, want) in MODES.into_iter().zip(want) {
                assert_eq!(shr_round(n, 2, mode), want, "{n} >> 2 {mode:?}");
            }
        }
        for mode in MODES {
            assert_eq!(shr_round(i64::MIN, 0, mode), i64::MIN);
            assert_eq!(shr_round(i64::MAX, 0, mode), i64::MAX);
            assert_eq!(shr_round(i64::MIN, 62, mode), -2);
        }
        // MAX / 2^62 = 1.99999...
        assert_eq!(shr_round(i64::MAX, 62, Floor), 1);
        assert_eq!(shr_round(i64::MAX, 62, Trunc), 1);
        assert_eq!(shr_round(i64::MAX, 62, Ceil), 2);
        assert_eq!(shr_round(i64::MAX, 62, NearestTiesEven), 2);
    }
}
