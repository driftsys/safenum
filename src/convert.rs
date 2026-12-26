use crate::Rounding;
use crate::wide::U128;

/// Saturate an `i64` into the `i32` range.
#[inline]
#[expect(
    clippy::cast_possible_truncation,
    reason = "the cast is in the branch where x is within the range of i32"
)]
pub(crate) const fn sat_i32(x: i64) -> i32 {
    if x > i32::MAX as i64 {
        i32::MAX
    } else if x < i32::MIN as i64 {
        i32::MIN
    } else {
        x as i32
    }
}

/// `x` brought into `[lo, hi]`: `lo` below it, `hi` above it. For
/// `lo > hi` the result is one of the two; nothing panics.
#[inline]
pub(crate) const fn clamp_i32(x: i32, lo: i32, hi: i32) -> i32 {
    if x < lo {
        lo
    } else if x > hi {
        hi
    } else {
        x
    }
}

/// The same for an `i64`.
#[inline]
pub(crate) const fn clamp_i64(x: i64, lo: i64, hi: i64) -> i64 {
    if x < lo {
        lo
    } else if x > hi {
        hi
    } else {
        x
    }
}

/// Does `x` fit in an `i32`?
#[inline]
pub(crate) const fn fits_i32(x: i64) -> bool {
    x >= i32::MIN as i64 && x <= i32::MAX as i64
}

/// `x` as an `i32`, or `None` if it does not fit: the one place where an
/// `i64` is narrowed.
#[inline]
#[expect(
    clippy::cast_possible_truncation,
    reason = "the cast follows the test that x fits"
)]
pub(crate) const fn to_i32(x: i64) -> Option<i32> {
    if fits_i32(x) { Some(x as i32) } else { None }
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
#[expect(
    clippy::arithmetic_side_effects,
    reason = "rem != 0 here, so d >= 2 and |t| <= 2^62: t - 1 and q + 1 fit; rem + d and d - r are in (0, d)"
)]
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

/// The magnitude of a rounded quotient, from the quotient `q` and the
/// remainder `r < d` of the magnitudes, for a quotient whose sign is
/// `negative`.
///
/// `q + 1` is only taken when `r != 0`, which implies `d >= 2`: with
/// `q <= 2^63`, as for the magnitudes of two `i64`, it cannot overflow.
#[inline(always)]
#[expect(
    clippy::arithmetic_side_effects,
    reason = "q + 1 only when r != 0, so d >= 2 and q, a quotient of a u64 by d, is below 2^63"
)]
const fn round_magnitude(q: u64, r: u64, d: u64, negative: bool, mode: Rounding) -> u64 {
    if rounds_up(r, d, negative, q & 1 != 0, mode) {
        q + 1
    } else {
        q
    }
}

/// Whether the magnitude of a quotient moves up by one: `r < d` is the
/// remainder of the magnitudes, `negative` the sign of the quotient and
/// `odd` the parity of its truncated magnitude.
#[inline(always)]
#[expect(
    clippy::arithmetic_side_effects,
    reason = "r < d by the precondition: d - r is in (0, d)"
)]
const fn rounds_up(r: u64, d: u64, negative: bool, odd: bool, mode: Rounding) -> bool {
    if r == 0 {
        return false;
    }
    match mode {
        // Rounding the magnitude up moves away from zero.
        Rounding::Floor => negative,
        Rounding::Ceil => !negative,
        Rounding::Trunc => false,
        Rounding::NearestTiesAway | Rounding::NearestTiesEven | Rounding::NearestTiesUp => {
            let rest = d - r; // in (0, d); avoids 2 * r
            if r > rest {
                true
            } else if r < rest {
                false
            } else {
                match mode {
                    Rounding::NearestTiesAway => true,
                    Rounding::NearestTiesUp => !negative,
                    _ => odd,
                }
            }
        }
    }
}

/// A divisor known when the program is compiled, with the multiplier that
/// replaces the division by it.
///
/// With `l` the number of bits of `d - 1`, so that `2^(l-1) < d <= 2^l`, the
/// multiplier is `m = ceil(2^(64+l) / d)`. Then `m * d` exceeds `2^(64+l)`
/// by less than `d`, hence by at most `2^l`, and for every `n < 2^64`
///
/// ```text
/// floor(n / d) = floor(n * m / 2^(64+l))
/// ```
///
/// (Granlund and Montgomery, "Division by invariant integers using
/// multiplication", 1994, theorem 4.2; `docs/math/division.md` gives the
/// proof). `m` has 65 bits: its low 64 are kept, and the leading one is an
/// addition of `n`.
///
/// A 64-bit processor is given this multiplication by its compiler for a
/// constant divisor. A 32-bit one is not: it calls its software division.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Divisor {
    /// The divisor.
    d: u64,
    /// `m - 2^64`.
    low: u64,
    /// `l`.
    bits: u32,
    /// The same divisor for a 128-bit dividend.
    wide: Reciprocal,
}

/// A divisor of a 128-bit dividend, with the reciprocal that replaces the
/// division by it: known when the program is compiled ([`Reciprocal::exact`],
/// inside a [`Divisor`]) or only when it runs ([`Reciprocal::of`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Reciprocal {
    /// The divisor.
    d: u64,
    /// `d` shifted left until its top bit is set.
    norm: u64,
    /// The shift that gives `norm`: the leading zeros of `d`.
    shift: u32,
    /// `floor((2^128 - 1) / norm) - 2^64`: the reciprocal of `norm`.
    recip: u64,
}

/// First approximations of a reciprocal, by the top nine bits of the
/// divisor: `floor((2^19 - 3 * 2^8) / d9)` for `d9` from 256 to 511.
#[expect(
    clippy::indexing_slicing,
    reason = "a constant: an index out of range would stop the build"
)]
#[expect(
    clippy::cast_possible_truncation,
    reason = "i < 256, and the quotient is at most (2^19 - 768) / 256 < 2^11"
)]
const RECIP_SEED: [u16; 256] = {
    let mut t = [0u16; 256];
    let mut i = 0;
    while i < 256 {
        t[i] = (((1u32 << 19) - (3 << 8)) / (256 + i as u32)) as u16;
        i += 1;
    }
    t
};

/// `2^97 / norm` to 34 bits, for `norm` with its top bit set: the table
/// and the first two steps of [`Reciprocal::of`], written again here so
/// that the compiled form of that function does not move. The value is
/// below `2^34` and below the true quotient, by less than `2^-32` of it.
/// Zero is unreachable: the top nine bits of `norm` are in `256..=511`.
///
/// Every step is arithmetic modulo `2^64` by design.
#[inline]
#[expect(
    clippy::arithmetic_side_effects,
    reason = "norm >> 24 is below 2^40, plus one"
)]
pub(crate) const fn recip34(norm: u64) -> u64 {
    let Some(v0) = at(&RECIP_SEED, ((norm >> 55) as usize).wrapping_sub(256)) else {
        return 0;
    };
    let v0 = v0 as u64;
    let d40 = (norm >> 24) + 1;
    // 21 bits, then 34.
    let v1 = (v0 << 11)
        .wrapping_sub(v0.wrapping_mul(v0).wrapping_mul(d40) >> 40)
        .wrapping_sub(1);
    let rest = (1u64 << 60).wrapping_sub(v1.wrapping_mul(d40));
    (v1 << 13).wrapping_add(v1.wrapping_mul(rest) >> 47)
}

impl Reciprocal {
    /// For a divisor known when the program is compiled, by one 128-bit
    /// division. Precondition: `d >= 1`, checked by [`Divisor::new`].
    #[expect(
        clippy::cast_possible_truncation,
        reason = "the quotient is in [2^64, 2^65): its low half is the reciprocal, by definition"
    )]
    #[expect(
        clippy::arithmetic_side_effects,
        reason = "d >= 1 by the precondition, so norm >= 2^63 is not zero"
    )]
    pub(crate) const fn exact(d: u64) -> Self {
        let shift = d.leading_zeros();
        let norm = d << shift;
        // norm >= 2^63: the quotient is in [2^64, 2^65), and its low half
        // is the reciprocal.
        let recip = (u128::MAX / norm as u128) as u64;
        Self {
            d,
            norm,
            shift,
            recip,
        }
    }

    /// For a divisor known only when the program runs, without a division:
    /// a table gives eleven bits of the reciprocal and three steps of
    /// Newton's iteration the rest (Möller and Granlund, 2011, algorithm 3).
    /// `None` for zero.
    ///
    /// Every step is arithmetic modulo `2^64` by design; the result is the
    /// same value as [`Reciprocal::exact`] gives, which the tests compare
    /// over every interval of the table.
    #[inline]
    #[expect(
        clippy::arithmetic_side_effects,
        reason = "norm >> 24 is below 2^40 and norm >> 1 below 2^63, each plus at most one"
    )]
    pub(crate) const fn of(d: u64) -> Option<Self> {
        if d == 0 {
            return None;
        }
        let shift = d.leading_zeros();
        let norm = d << shift;
        // The top nine bits of norm are in 256..=511.
        let Some(v0) = at(&RECIP_SEED, ((norm >> 55) as usize).wrapping_sub(256)) else {
            return None;
        };
        let v0 = v0 as u64;
        let d40 = (norm >> 24) + 1;
        // 21 bits, then 34.
        let v1 = (v0 << 11)
            .wrapping_sub(v0.wrapping_mul(v0).wrapping_mul(d40) >> 40)
            .wrapping_sub(1);
        let rest = (1u64 << 60).wrapping_sub(v1.wrapping_mul(d40));
        let v2 = (v1 << 13).wrapping_add(v1.wrapping_mul(rest) >> 47);
        // The error of v2 against the full divisor, taken on its half.
        let d0 = norm & 1;
        let d63 = (norm >> 1) + d0;
        let e = ((v2 >> 1) & d0.wrapping_neg()).wrapping_sub(v2.wrapping_mul(d63));
        let v3 = (U128::mul(v2, e).hi >> 1).wrapping_add(v2 << 31);
        // The last correction: v3 - floor((v3 + 2^64 + 1) * norm / 2^64).
        let p = U128::mul(v3, norm);
        let (_, carry) = p.lo.overflowing_add(norm);
        let recip = v3.wrapping_sub(p.hi.wrapping_add(norm).wrapping_add(carry as u64));
        Some(Self {
            d,
            norm,
            shift,
            recip,
        })
    }
}

impl Divisor {
    /// The multiplier for `d`. Precondition: `1 <= d <= 2^63`; evaluated in
    /// a constant, where a `d` out of that range stops the build.
    #[expect(
        clippy::cast_possible_truncation,
        reason = "m is in [2^64, 2^65): its low half is m - 2^64, the part that is kept"
    )]
    #[expect(
        clippy::arithmetic_side_effects,
        reason = "d >= 1 is asserted above; d - 1 < 2^63 has at most 63 bits, so bits <= 63 and 64 + bits <= 127"
    )]
    pub(crate) const fn new(d: u64) -> Self {
        assert!(d >= 1 && d <= 1 << 63, "Divisor: out of range");
        // The bits of d - 1: zero for d = 1.
        let bits = 64 - (d - 1).leading_zeros();
        // 64 + bits <= 127, so 2^(64 + bits) fits; d * m < 2^(65 + bits).
        let power = 1u128 << (64 + bits);
        let m = power.div_ceil(d as u128);
        // m is in [2^64, 2^65): its low half is m - 2^64.
        Self {
            d,
            low: m as u64,
            bits,
            wide: Reciprocal::exact(d),
        }
    }

    /// `(floor(n / d), n mod d)`, for every `n`.
    #[inline]
    #[expect(
        clippy::arithmetic_side_effects,
        reason = "bits is not zero in that branch"
    )]
    pub(crate) const fn div_rem(self, n: u64) -> (u64, u64) {
        // floor(n * m / 2^64) = n + t, with t the high half of n * low. The
        // sum may reach 2^65, so it is halved first: (n - t) / 2 + t is
        // floor((n + t) / 2), since t <= n. None of the three operations
        // below can wrap, by the claim above; they are written in their
        // wrapping form so that this does not have to be shown again by
        // every caller's proof.
        let t = U128::mul(n, self.low).hi;
        let half = (n.wrapping_sub(t) >> 1).wrapping_add(t);
        // For d = 1 the multiplier is 2^64 and t is zero: the quotient is n.
        let q = if self.bits == 0 {
            n
        } else {
            half >> (self.bits - 1)
        };
        // Exact, and below d: the product cannot pass n.
        (q, n.wrapping_sub(q.wrapping_mul(self.d)))
    }
}

#[cfg(any(test, kani))]
impl Divisor {
    /// `(floor(n / d), n mod d)` for a 128-bit `n`.
    #[inline]
    pub(crate) const fn div_rem_wide(self, n: u128) -> (u128, u64) {
        self.wide.div_rem_wide(n)
    }
}

impl Reciprocal {
    /// One digit of the long division by `norm`: the quotient and the
    /// remainder of `u1 * 2^64 + u0`, for `u1 < norm`.
    ///
    /// Möller and Granlund, "Improved division by invariant integers", 2011,
    /// algorithm 4: the first estimate of the quotient, from the
    /// reciprocal, is right or one off in either direction, and the two
    /// tests on the remainder settle it. The arithmetic is modulo `2^64`
    /// by design.
    #[inline(always)]
    const fn digit(self, u1: u64, u0: u64) -> (u64, u64) {
        let p = U128::mul(self.recip, u1);
        let (q0, carry) = p.lo.overflowing_add(u0);
        let mut q1 =
            p.hi.wrapping_add(u1)
                .wrapping_add(carry as u64)
                .wrapping_add(1);
        let mut r = u0.wrapping_sub(q1.wrapping_mul(self.norm));
        if r > q0 {
            q1 = q1.wrapping_sub(1);
            r = r.wrapping_add(self.norm);
        }
        if r >= self.norm {
            q1 = q1.wrapping_add(1);
            r = r.wrapping_sub(self.norm);
        }
        (q1, r)
    }

    /// `(floor(n / d), n mod d)` for a 128-bit `n`, by two digits of long
    /// division, for every `n`.
    #[inline(always)]
    #[expect(
        clippy::cast_possible_truncation,
        reason = "the two casts take the high and the low limb of n"
    )]
    #[expect(
        clippy::arithmetic_side_effects,
        reason = "the shift counts the leading zeros of d >= 1: at most 63"
    )]
    pub(crate) const fn div_rem_wide(self, n: u128) -> (u128, u64) {
        let (hi, lo) = ((n >> 64) as u64, n as u64);
        // n * 2^shift, on three limbs. The complement of the shift is
        // taken in two steps, so that a shift of zero stays in range.
        let s = self.shift;
        let u2 = (hi >> 1) >> (63 - s);
        let u1 = (hi << s) | ((lo >> 1) >> (63 - s));
        let u0 = lo << s;
        // u2 < 2^shift <= norm: the first digit is in range, and each
        // remainder is below norm for the next.
        let (q1, r1) = self.digit(u2, u1);
        let (q0, r0) = self.digit(r1, u0);
        (((q1 as u128) << 64) | q0 as u128, r0 >> s)
    }
}

/// [`div_round_wide`](crate::int128::div_round_wide) by a divisor prepared
/// at compile time: the same result, by multiplications.
/// Precondition: the divisor is below `2^63`.
///
/// Under the model checker this is the division itself, as for
/// [`div_round_by`].
#[inline]
pub(crate) const fn div_round_wide_by(n: i128, by: Divisor, mode: Rounding) -> i128 {
    #[cfg(kani)]
    {
        crate::int128::div_round_wide(n, by.d as i128, mode)
    }
    #[cfg(not(kani))]
    {
        div_round_wide_by_mul(n, by, mode)
    }
}

/// [`div_round_wide_by`] as compiled: two digits of long division.
#[inline]
pub(crate) const fn div_round_wide_by_mul(n: i128, by: Divisor, mode: Rounding) -> i128 {
    div_round_wide_recip(n, by.wide, mode)
}

/// [`div_round_wide`](crate::int128::div_round_wide) by a divisor known
/// only when the program runs, `0 < d <= 2^63`: the same result, by a
/// reciprocal computed without a division and two digits of long division,
/// in place of a loop of one step per bit on a 32-bit processor. Zero for
/// `d = 0`, which the callers exclude.
///
/// Under the model checker this is the division itself, as for
/// [`div_round_by`].
#[inline]
pub(crate) const fn div_round_wide_run(n: i128, d: u64, mode: Rounding) -> i128 {
    #[cfg(kani)]
    {
        crate::int128::div_round_wide(n, d as i128, mode)
    }
    #[cfg(not(kani))]
    {
        div_round_wide_run_mul(n, d, mode)
    }
}

/// [`div_round_wide_run`] as compiled.
#[inline]
pub(crate) const fn div_round_wide_run_mul(n: i128, d: u64, mode: Rounding) -> i128 {
    match Reciprocal::of(d) {
        Some(by) => div_round_wide_recip(n, by, mode),
        None => 0,
    }
}

/// The rounded quotient of a 128-bit value by a divisor with its
/// reciprocal. Always inlined: with a compile-time reciprocal its shifts
/// and its multiplier are then constants.
#[inline(always)]
#[expect(
    clippy::arithmetic_side_effects,
    reason = "q + 1 only when r != 0, so d >= 2 and q <= 2^126"
)]
const fn div_round_wide_recip(n: i128, by: Reciprocal, mode: Rounding) -> i128 {
    let negative = n.is_negative();
    let (q, r) = by.div_rem_wide(n.unsigned_abs());
    // q <= 2^127, and q + 1 only for d >= 2, where q <= 2^126.
    let mag = if rounds_up(r, by.d, negative, q & 1 != 0, mode) {
        q + 1
    } else {
        q
    };
    if negative {
        // mag <= 2^127: the bits of -mag, with 2^127 for i128::MIN.
        mag.cast_signed().wrapping_neg()
    } else {
        mag.cast_signed()
    }
}

/// [`div_round_pos`] by a divisor prepared at compile time: the same
/// result, by a multiplication. Precondition: the divisor is below `2^63`.
///
/// Under the model checker this is [`div_round_pos`] itself. A proof of an
/// operation that divides by its scale would otherwise have to carry a
/// symbolic 64-bit multiplication, which the solver does not finish; the
/// harnesses on [`div_round_by_mul`] and the unit tests establish that the
/// two agree, and `docs/guide/proofs.md` says on which domain each does.
#[inline]
pub(crate) const fn div_round_by(n: i64, by: Divisor, mode: Rounding) -> i64 {
    #[cfg(kani)]
    {
        div_round_pos(n, by.d as i64, mode)
    }
    #[cfg(not(kani))]
    {
        div_round_by_mul(n, by, mode)
    }
}

/// [`div_round_by`] as compiled: one multiplication for the quotient.
#[inline]
pub(crate) const fn div_round_by_mul(n: i64, by: Divisor, mode: Rounding) -> i64 {
    let negative = n.is_negative();
    let (q, r) = by.div_rem(n.unsigned_abs());
    // q <= 2^63, reached only for i64::MIN by one, which no rounding moves.
    let mag = round_magnitude(q, r, by.d, negative, mode);
    if negative {
        // mag <= 2^63: the bits of -mag, with 2^63 for i64::MIN.
        mag.cast_signed().wrapping_neg()
    } else {
        mag.cast_signed()
    }
}

/// [`div_round`] for a negative divisor. Precondition: `den < 0`.
///
/// Works on unsigned magnitudes, so `i64::MIN` needs no special case as a
/// dividend or as a divisor.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "r < ud; q + 1 only when r != 0, so ud >= 2 and q <= 2^62"
)]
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
        Some(mag.cast_signed())
    } else {
        None // i64::MIN / -1
    }
}

/// `round(n / 2^k, mode)` with shifts only: [`div_round`] for a power-of-two
/// divisor. Precondition: `k <= 62`.
#[inline]
#[expect(
    clippy::arithmetic_side_effects,
    reason = "k is in 1..=62 after the return for zero: 2^k <= 2^62 and k - 1 >= 0; |q| <= 2^62, so q + 1 fits"
)]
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
#[expect(
    clippy::arithmetic_side_effects,
    reason = "called on an exact tie only, where the divisor is at least 2: |q| <= 2^62"
)]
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

/// The highest power of four that is at most `n`, the bit the square root
/// starts from; zero for `n = 0`. Its position is the bit length of `n`
/// less one, rounded down to an even number.
pub(crate) const fn sqrt_start(n: u64) -> u64 {
    // A shift by 64, for n = 0, has no result: no bit to start from.
    match (1u64 << 62).checked_shr(n.leading_zeros() & !1) {
        Some(bit) => bit,
        None => 0,
    }
}

/// Integer square root with remainder: the largest `q` with `q * q <= n`,
/// and `n - q * q` (which is at most `2 * q`).
///
/// Digit-by-digit method, no division and no multiplication. The loop
/// starts at the highest power of four in `n` ([`sqrt_start`]): the steps
/// above it would subtract nothing, since their bit alone exceeds `n`. It
/// runs once per bit of the root: half the bit length of `n`, rounded up,
/// so 32 times at most and not at all for zero.
///
/// The steps are taken in two loops: on the high words while the bit is
/// there, then on the whole value. A step costs less in the first, so
/// the 32 steps of the largest radicand cost less than 32 steps on the
/// whole value.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "q is below 2^63 and has no bit at or below the current one, in either phase, so the sums fit (below 2^31 on the high words); the remainder is tested against t before the subtraction; the two words of the remainder are joined by a sum of disjoint bits"
)]
pub(crate) const fn isqrt_rem(n: u64) -> (u64, u64) {
    // Zero has no step. Leaving here, both loops below are entered with a
    // bit to decide.
    if n == 0 {
        return (0, 0);
    }
    let start = sqrt_start(n);
    let (mut rem_hi, mut q_hi) = ((n >> 32) as u32, 0u32);
    let mut bit;
    if start >> 32 != 0 {
        // The steps whose bit is in the high word. The root so far has no
        // bit below that one, so its low word is zero, t is a multiple of
        // 2^32 and the low word of the remainder takes no part: these
        // steps run on the high words alone.
        let mut bit_hi = (start >> 32) as u32;
        while bit_hi != 0 {
            let t = q_hi + bit_hi;
            q_hi >>= 1;
            if rem_hi >= t {
                rem_hi -= t;
                q_hi += bit_hi;
            }
            bit_hi >>= 2;
        }
        bit = 1u32 << 30;
    } else {
        #[expect(
            clippy::cast_possible_truncation,
            reason = "in this branch the start is below 2^32"
        )]
        {
            bit = start as u32;
        }
    }
    // The steps whose bit is in the low word, on the whole value.
    let mut rem = ((rem_hi as u64) << 32) + (n & 0xffff_ffff);
    let mut q = (q_hi as u64) << 32;
    while bit != 0 {
        let t = q + bit as u64;
        q >>= 1;
        if rem >= t {
            rem -= t;
            q += bit as u64;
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
#[expect(
    clippy::arithmetic_side_effects,
    reason = "q is the root of a u64, below 2^32"
)]
pub(crate) const fn sqrt_round(n: u64, mode: Rounding) -> u64 {
    let (q, rem) = isqrt_rem(n);
    let up = match mode {
        Rounding::Floor | Rounding::Trunc => false,
        Rounding::Ceil => rem != 0,
        Rounding::NearestTiesAway | Rounding::NearestTiesEven | Rounding::NearestTiesUp => rem > q,
    };
    q + up as u64
}

/// The mean of two i32 values rounded per `mode`, without overflow.
///
/// `(a & b) + ((a ^ b) >> 1)` is the floor of the mean: the bits the two
/// share, plus half of the bits that differ. The mean is that floor exactly,
/// or that floor plus one half when the sum is odd; a half is a tie, so the
/// three nearest modes differ here.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "the floor of the mean lies between the operands; it is below the larger one when the sum is odd, so one more fits"
)]
pub(crate) const fn midpoint_i32(a: i32, b: i32, mode: Rounding) -> i32 {
    let floor = (a & b) + ((a ^ b) >> 1);
    if (a ^ b) & 1 == 0 {
        return floor;
    }
    // The exact mean is floor + 1/2: positive when floor >= 0.
    let up = match mode {
        Rounding::Floor => false,
        Rounding::Ceil | Rounding::NearestTiesUp => true,
        Rounding::Trunc => floor < 0,
        Rounding::NearestTiesAway => floor >= 0,
        Rounding::NearestTiesEven => floor & 1 != 0,
    };
    if up { floor + 1 } else { floor }
}

/// The mean of two i64 values rounded per `mode`, without overflow.
///
/// `(a & b) + ((a ^ b) >> 1)` is the floor of the mean: the bits the two
/// share, plus half of the bits that differ. The mean is that floor exactly,
/// or that floor plus one half when the sum is odd; a half is a tie, so the
/// three nearest modes differ here.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "the floor of the mean lies between the operands; it is below the larger one when the sum is odd, so one more fits"
)]
pub(crate) const fn midpoint_i64(a: i64, b: i64, mode: Rounding) -> i64 {
    let floor = (a & b) + ((a ^ b) >> 1);
    if (a ^ b) & 1 == 0 {
        return floor;
    }
    // The exact mean is floor + 1/2: positive when floor >= 0.
    let up = match mode {
        Rounding::Floor => false,
        Rounding::Ceil | Rounding::NearestTiesUp => true,
        Rounding::Trunc => floor < 0,
        Rounding::NearestTiesAway => floor >= 0,
        Rounding::NearestTiesEven => floor & 1 != 0,
    };
    if up { floor + 1 } else { floor }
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
#[expect(
    clippy::cast_possible_truncation,
    reason = "the result lies between y0 and y1, two i32"
)]
#[expect(
    clippy::arithmetic_side_effects,
    reason = "|dy| < 2^32 and num <= den < 2^32: the product is below 2^64; q <= |dy| and y0 is an i32, so the sums are below 2^34; r < den; 2 * rem < 2^33"
)]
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
        // q <= |dy| < 2^32: it keeps its value as an i64.
        let step = q.cast_signed();
        (y0 as i64 + if dy >= 0 { step } else { -step }, r)
    } else {
        (y0 as i64 - q.cast_signed() - 1, den - r)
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
    extern crate std;
    use std::{vec, vec::Vec};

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

    /// The loop starts at the highest power of four in the radicand, so it
    /// runs once per bit of the root.
    #[test]
    fn sqrt_start_is_the_highest_power_of_four() {
        for (n, start) in [
            (0u64, 0u64),
            (1, 1),
            (2, 1),
            (3, 1),
            (4, 4),
            (15, 4),
            (16, 16),
            (63, 16),
            (64, 64),
            ((1 << 32) - 1, 1 << 30),
            (1 << 32, 1 << 32),
            (1 << 61, 1 << 60),
            ((1 << 62) - 1, 1 << 60),
            (1 << 62, 1 << 62),
            (1 << 63, 1 << 62),
            (u64::MAX, 1 << 62),
        ] {
            assert_eq!(sqrt_start(n), start, "{n}");
        }
        // Every bit length: the start is a power of four, at most n, and
        // four times it is above n.
        for k in 0..64 {
            for n in [1u64 << k, (1 << k) | 1, ((1u128 << (k + 1)) - 1) as u64] {
                let start = sqrt_start(n);
                assert!(start.is_power_of_two() && start.trailing_zeros() & 1 == 0);
                assert!(start <= n && n / 4 < start, "{n}");
                // The steps of the loop: one per bit of the root.
                let steps = start.trailing_zeros() / 2 + 1;
                assert_eq!(steps, (k + 2) / 2, "{n}");
                assert_eq!(64 - isqrt_rem(n).0.leading_zeros(), steps, "{n}");
            }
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

    /// Divisors for the multiplier tests: every power of ten of the
    /// formats, and the ends and the awkward middles of the range.
    fn divisors() -> Vec<u64> {
        let mut ds: Vec<u64> = (0..=18).map(|k| 10u64.pow(k)).collect();
        ds.extend([2, 3, 5, 7, 641, 0xFFFF_FFFF, 0x1_0000_0000, 0x1_0000_0001]);
        ds.extend([
            (1 << 62) - 1,
            1 << 62,
            (1 << 62) + 1,
            (1 << 63) - 1,
            1 << 63,
        ]);
        ds
    }

    /// A fixed pseudo-random sequence (a 64-bit linear congruence).
    fn sequence(len: usize) -> Vec<u64> {
        let mut x = 0x9E37_79B9_7F4A_7C15u64;
        (0..len)
            .map(|_| {
                x = x
                    .wrapping_mul(6_364_136_223_846_793_005)
                    .wrapping_add(1_442_695_040_888_963_407);
                x ^ (x >> 29)
            })
            .collect()
    }

    /// The sequence two by two, as the limbs of 128-bit values.
    fn pairs(seq: &[u64]) -> impl Iterator<Item = (u64, u64)> + '_ {
        seq.as_chunks::<2>().0.iter().map(|&[a, b]| (a, b))
    }

    /// Dividends around the multiples of `d` and at the ends of the range.
    fn dividends(d: u64) -> Vec<u64> {
        let mut ns = vec![0, 1, 2, u64::MAX, u64::MAX - 1, 1 << 63, (1 << 63) - 1];
        for k in [1, 2, 3, 1000, u64::MAX / d] {
            if let Some(m) = d.checked_mul(k) {
                ns.extend([
                    m.wrapping_sub(1),
                    m,
                    m.saturating_add(1),
                    m.saturating_add(d / 2),
                ]);
            }
        }
        ns.extend(sequence(200));
        ns.extend(sequence(200).iter().map(|x| x % d.saturating_mul(1000)));
        ns
    }

    #[test]
    fn divisor_constants() {
        // d = 1: the multiplier is 2^64 itself.
        let one = Divisor::new(1);
        assert_eq!((one.low, one.bits), (0, 0));
        assert_eq!(
            (one.wide.norm, one.wide.shift, one.wide.recip),
            (1 << 63, 63, u64::MAX)
        );
        // d = 10: ceil(2^68 / 10) - 2^64, and floor((2^128 - 1) / (10 * 2^60)) - 2^64.
        let ten = Divisor::new(10);
        assert_eq!((ten.d, ten.low, ten.bits), (10, 0x9999_9999_9999_999A, 4));
        assert_eq!(
            (ten.wide.norm, ten.wide.shift, ten.wide.recip),
            (10 << 60, 60, 0x9999_9999_9999_9999)
        );
        // A power of two: the multiplier is again 2^64.
        let p = Divisor::new(1 << 20);
        assert_eq!((p.low, p.bits, p.wide.shift), (0, 20, 43));
        // The largest divisor.
        let top = Divisor::new(1 << 63);
        assert_eq!((top.low, top.bits), (0, 63));
        assert_eq!(
            (top.wide.norm, top.wide.shift, top.wide.recip),
            (1 << 63, 0, u64::MAX)
        );
    }

    #[test]
    #[should_panic(expected = "Divisor: out of range")]
    fn divisor_zero_is_refused() {
        let _ = Divisor::new(0);
    }

    #[test]
    #[should_panic(expected = "Divisor: out of range")]
    fn divisor_above_range_is_refused() {
        let _ = Divisor::new((1 << 63) + 1);
    }

    #[test]
    fn divisor_div_rem_matches_division() {
        for d in divisors() {
            let by = Divisor::new(d);
            for n in dividends(d) {
                assert_eq!(by.div_rem(n), (n / d, n % d), "{n} / {d}");
            }
        }
    }

    #[test]
    fn div_round_by_matches_div_round_pos() {
        for d in divisors() {
            let by = Divisor::new(d);
            // Below 2^63, so that the reference accepts the divisor.
            let Ok(den) = i64::try_from(d) else { continue };
            for n in dividends(d) {
                for n in [n as i64, (n as i64).wrapping_neg(), i64::MIN, i64::MAX] {
                    for mode in MODES {
                        let want = div_round_pos(n, den, mode);
                        assert_eq!(div_round_by(n, by, mode), want, "{n} / {d} {mode:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn div_round_by_values() {
        let by = Divisor::new(100);
        //                 Floor Ceil Trunc Away Even Up
        let rows: [(i64, [i64; 6]); 8] = [
            (250, [2, 3, 2, 3, 2, 3]),
            (-250, [-3, -2, -2, -3, -2, -2]),
            (350, [3, 4, 3, 4, 4, 4]),
            (-350, [-4, -3, -3, -4, -4, -3]),
            (249, [2, 3, 2, 2, 2, 2]),
            (-251, [-3, -2, -2, -3, -3, -3]),
            (300, [3, 3, 3, 3, 3, 3]),
            (-1, [-1, 0, 0, 0, 0, 0]),
        ];
        for (n, want) in rows {
            for (mode, w) in MODES.into_iter().zip(want) {
                assert_eq!(div_round_by(n, by, mode), w, "{n} {mode:?}");
            }
        }
        // The one quotient of magnitude 2^63.
        for mode in MODES {
            assert_eq!(div_round_by(i64::MIN, Divisor::new(1), mode), i64::MIN);
        }
    }

    #[test]
    fn divisor_div_rem_wide_matches_division() {
        for d in divisors() {
            let by = Divisor::new(d);
            let seq = sequence(300);
            let mut ns = vec![0u128, 1, u128::MAX, u128::MAX - 1, 1 << 127, (1 << 127) - 1];
            ns.extend([(1 << 64) - 1, 1 << 64, (1 << 64) + 1]);
            for k in [
                1u128,
                2,
                1 << 63,
                1 << 64,
                (1 << 64) + 1,
                u128::MAX / d as u128,
            ] {
                let m = d as u128 * k;
                ns.extend([
                    m.wrapping_sub(1),
                    m,
                    m.saturating_add(1),
                    m.saturating_add(d as u128 / 2),
                ]);
            }
            ns.extend(pairs(&seq).map(|(a, b)| ((a as u128) << 64) | b as u128));
            // Small quotients too: a high limb below the divisor.
            ns.extend(pairs(&seq).map(|(a, b)| (((a % d) as u128) << 64) | b as u128));
            ns.extend(seq.iter().map(|&x| x as u128));
            for n in ns {
                let want = (n / d as u128, (n % d as u128) as u64);
                assert_eq!(by.div_rem_wide(n), want, "{n} / {d}");
            }
        }
    }

    #[test]
    fn div_round_wide_by_matches_div_round_wide() {
        use crate::int128::div_round_wide;
        for d in divisors() {
            let by = Divisor::new(d);
            let seq = sequence(120);
            let mut ns = vec![0i128, 1, -1, i128::MAX, i128::MIN, i128::MIN + 1];
            for k in [1i128, 3, 1 << 62, (1 << 63) - 1] {
                let m = d as i128 * k;
                ns.extend([m - 1, m, m + 1, m + d as i128 / 2, m + d as i128 / 2 + 1]);
            }
            ns.extend(pairs(&seq).map(|(a, b)| (((a as u128) << 64) | b as u128) as i128));
            ns.extend(seq.iter().map(|&x| x as i128 - (1 << 63)));
            for n in ns {
                for n in [n, n.wrapping_neg()] {
                    for mode in MODES {
                        let want = div_round_wide(n, d as i128, mode);
                        assert_eq!(div_round_wide_by(n, by, mode), want, "{n} / {d} {mode:?}");
                    }
                }
            }
        }
    }

    /// Normalised divisors at both ends of each interval of the seed
    /// table, where the first approximation is worst, and in between.
    fn normalised() -> Vec<u64> {
        let mut ds = Vec::new();
        for d9 in 256u64..512 {
            let lo = d9 << 55;
            let hi = lo | ((1 << 55) - 1);
            ds.extend([
                lo,
                lo + 1,
                lo + 2,
                hi - 1,
                hi,
                lo | (1 << 54),
                lo | 0x2A_AAAA_AAAA_AAAA,
            ]);
            ds.extend([lo | (1 << 24), lo | ((1 << 24) - 1), lo | ((1 << 24) + 1)]);
        }
        ds.extend(sequence(20_000).iter().map(|x| x | (1 << 63)));
        ds
    }

    /// The 34-bit reciprocal: below `2^34` and below `2^97 / norm`, by
    /// less than `2^-32` of it. Over every interval of the table and on
    /// random divisors; the largest shortfall is recorded.
    #[test]
    fn recip34_is_just_below_the_reciprocal() {
        // By hand: for 2^63 the table gives 2045, then 2^21 - 1 and
        // 2^34 - 1; for the largest divisor the quotient is just above
        // 2^33, and the value just below.
        assert_eq!(recip34(1 << 63), (1 << 34) - 1);
        assert_eq!(recip34(u64::MAX), (1 << 33) - 1);
        let mut worst = 0u128;
        for norm in normalised() {
            let v = recip34(norm);
            assert!(v >> 34 == 0, "{norm:#x}");
            let (full, got) = (1u128 << 97, v as u128 * norm as u128);
            assert!(got < full, "{norm:#x}");
            // The shortfall in units of 2^-40 of the quotient.
            let short = (full - got) >> 57;
            assert!(short < 256, "{norm:#x}: {short}");
            worst = worst.max(short);
        }
        // 2^-32.6 at the worst: between 150 and 170 units.
        assert!(worst > 150 && worst < 170, "{worst}");
    }

    #[test]
    fn reciprocal_of_is_exact() {
        // Every divisor, normalised or not, gets the reciprocal that the
        // 128-bit division gives.
        for norm in normalised() {
            for shift in [0, 1, 7, 31, 32, 33, 62, 63] {
                let d = norm >> shift;
                assert_eq!(Reciprocal::of(d), Some(Reciprocal::exact(d)), "{d:#x}");
            }
        }
        for d in divisors() {
            assert_eq!(Reciprocal::of(d), Some(Reciprocal::exact(d)), "{d}");
        }
        for d in 1..=70_000u64 {
            assert_eq!(Reciprocal::of(d), Some(Reciprocal::exact(d)), "{d}");
        }
        assert_eq!(Reciprocal::of(u64::MAX), Some(Reciprocal::exact(u64::MAX)));
        assert_eq!(Reciprocal::of(0), None);
    }

    #[test]
    fn reciprocal_values() {
        let made = |d, norm, shift, recip| {
            Some(Reciprocal {
                d,
                norm,
                shift,
                recip,
            })
        };
        // floor((2^128 - 1) / 2^63) - 2^64 = 2^64 - 1, for every power of two.
        for k in 0..64 {
            let want = made(1 << k, 1 << 63, 63 - k, u64::MAX);
            assert_eq!(Reciprocal::of(1 << k), want);
        }
        // The largest divisor: floor((2^128 - 1) / (2^64 - 1)) - 2^64 = 1.
        assert_eq!(Reciprocal::of(u64::MAX), made(u64::MAX, u64::MAX, 0, 1));
        // 3 * 2^62: floor((2^128 - 1) / (3 * 2^62)) - 2^64 = floor(2^66 / 3) - 2^64.
        let third = made(3, 3 << 62, 62, 0x5555_5555_5555_5555);
        assert_eq!(Reciprocal::of(3), third);
        assert_eq!(RECIP_SEED.first(), Some(&2045));
        assert_eq!(RECIP_SEED.last(), Some(&1024));
    }

    #[test]
    fn div_round_wide_run_matches_div_round_wide() {
        use crate::int128::div_round_wide;
        let seq = sequence(400);
        let mut ds = divisors();
        ds.extend(seq.iter().take(60).map(|x| (x >> 1).max(1)));
        ds.extend(seq.iter().take(60).map(|x| (x >> 40).max(1)));
        for d in ds {
            let mut ns = vec![0i128, 1, -1, i128::MAX, i128::MIN, i128::MIN + 1];
            for k in [1i128, 3, 1 << 62, (1 << 63) - 1] {
                let m = d as i128 * k;
                ns.extend([m - 1, m, m + 1, m + d as i128 / 2, m + d as i128 / 2 + 1]);
            }
            ns.extend(
                pairs(&seq)
                    .take(60)
                    .map(|(a, b)| (((a as u128) << 64) | b as u128) as i128),
            );
            ns.extend(seq.iter().take(60).map(|&x| x as i128 - (1 << 63)));
            for n in ns {
                for n in [n, n.wrapping_neg()] {
                    for mode in MODES {
                        let want = div_round_wide(n, d as i128, mode);
                        assert_eq!(div_round_wide_run(n, d, mode), want, "{n} / {d} {mode:?}");
                    }
                }
            }
        }
        // Outside the precondition: zero, not a panic.
        assert_eq!(div_round_wide_run(7, 0, Floor), 0);
    }

    #[test]
    fn div_round_wide_run_values() {
        let big = 1i128 << 100;
        //                  Floor Ceil Trunc Away Even Up
        let rows: [(i128, u64, [i128; 6]); 5] = [
            (250, 100, [2, 3, 2, 3, 2, 3]),
            (-250, 100, [-3, -2, -2, -3, -2, -2]),
            (-350, 100, [-4, -3, -3, -4, -4, -3]),
            (big * 6 + 3, 6, [big, big + 1, big, big + 1, big, big + 1]),
            (-7, 1 << 63, [-1, 0, 0, 0, 0, 0]),
        ];
        for (n, d, want) in rows {
            for (mode, w) in MODES.into_iter().zip(want) {
                assert_eq!(div_round_wide_run(n, d, mode), w, "{n} / {d} {mode:?}");
            }
        }
    }

    #[test]
    fn div_round_wide_by_values() {
        let by = Divisor::new(100);
        let big = 1i128 << 100;
        //                  Floor Ceil Trunc Away Even Up
        let rows: [(i128, [i128; 6]); 6] = [
            (250, [2, 3, 2, 3, 2, 3]),
            (-250, [-3, -2, -2, -3, -2, -2]),
            (350, [3, 4, 3, 4, 4, 4]),
            (-350, [-4, -3, -3, -4, -4, -3]),
            (big * 100 + 50, [big, big + 1, big, big + 1, big, big + 1]),
            (
                -big * 100 - 150,
                [-big - 2, -big - 1, -big - 1, -big - 2, -big - 2, -big - 1],
            ),
        ];
        for (n, want) in rows {
            for (mode, w) in MODES.into_iter().zip(want) {
                assert_eq!(div_round_wide_by(n, by, mode), w, "{n} {mode:?}");
            }
        }
        for mode in MODES {
            assert_eq!(
                div_round_wide_by(i128::MIN, Divisor::new(1), mode),
                i128::MIN
            );
        }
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

    /// The mean on every pair of a window around zero and at both ends of
    /// the range, against the rounded quotient of the sum formed on 128 bits.
    #[test]
    fn midpoint_matches_the_rounded_half_sum() {
        let want = |a: i128, b: i128, mode| {
            let (sum, floor) = (a + b, (a + b).div_euclid(2));
            if sum % 2 == 0 {
                return floor;
            }
            // The mean is floor + 1/2.
            match mode {
                Floor => floor,
                Ceil | NearestTiesUp => floor + 1,
                Trunc => floor + i128::from(sum < 0),
                NearestTiesAway => floor + i128::from(sum > 0),
                NearestTiesEven => floor + floor.rem_euclid(2),
            }
        };
        let near = |c: i128| (c - 9..=c + 9).collect::<Vec<i128>>();
        for mode in MODES {
            let mut small = near(0);
            small.extend(near(i128::from(i32::MIN) + 9));
            small.extend(near(i128::from(i32::MAX) - 9));
            for &a in &small {
                for &b in &small {
                    let got = midpoint_i32(a as i32, b as i32, mode);
                    assert_eq!(i128::from(got), want(a, b, mode), "{a} {b} {mode:?}");
                }
            }
            let mut wide = near(0);
            wide.extend(near(i128::from(i64::MIN) + 9));
            wide.extend(near(i128::from(i64::MAX) - 9));
            for &a in &wide {
                for &b in &wide {
                    let got = midpoint_i64(a as i64, b as i64, mode);
                    assert_eq!(i128::from(got), want(a, b, mode), "{a} {b} {mode:?}");
                }
            }
        }
        // One case per mode, spelled out: the mean of 2 and 5 is 3.5, of
        // -2 and -5 is -3.5, of 1 and 2 is 1.5, of -1 and 0 is -0.5.
        let cases = [
            (Floor, 3, -4, 1, -1),
            (Ceil, 4, -3, 2, 0),
            (Trunc, 3, -3, 1, 0),
            (NearestTiesAway, 4, -4, 2, -1),
            (NearestTiesEven, 4, -4, 2, 0),
            (NearestTiesUp, 4, -3, 2, 0),
        ];
        for (mode, pos, neg, low, half) in cases {
            assert_eq!(midpoint_i32(2, 5, mode), pos, "{mode:?}");
            assert_eq!(midpoint_i32(-2, -5, mode), neg, "{mode:?}");
            assert_eq!(midpoint_i32(1, 2, mode), low, "{mode:?}");
            assert_eq!(midpoint_i32(-1, 0, mode), half, "{mode:?}");
            assert_eq!(midpoint_i64(2, 5, mode), i64::from(pos), "{mode:?}");
            assert_eq!(midpoint_i64(-5, -2, mode), i64::from(neg), "{mode:?}");
            assert_eq!(midpoint_i64(2, 1, mode), i64::from(low), "{mode:?}");
            assert_eq!(midpoint_i64(0, -1, mode), i64::from(half), "{mode:?}");
        }
    }
}
