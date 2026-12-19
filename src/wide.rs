//! Unsigned 128-bit values held as two 64-bit halves.
//!
//! The faithful kernels need products and shifts wider than 64 bits. They
//! are built here from 64-bit operations only, so that no 128-bit
//! arithmetic is required of the target.

use crate::Rounding;

/// The value `hi * 2^64 + lo`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct U128 {
    pub(crate) hi: u64,
    pub(crate) lo: u64,
}

const LOW32: u64 = 0xffff_ffff;

impl U128 {
    pub(crate) const ONE: Self = Self { hi: 0, lo: 1 };

    /// The exact product `a * b`, from four 32-bit by 32-bit products.
    #[expect(
        clippy::arithmetic_side_effects,
        reason = "the halves are below 2^32: each product fits; mid is three terms below 2^32; hi is the high half of a product, below 2^64; the parts of lo have no bit in common"
    )]
    pub(crate) const fn mul(a: u64, b: u64) -> Self {
        let (a1, a0) = (a >> 32, a & LOW32);
        let (b1, b0) = (b >> 32, b & LOW32);
        let (p00, p01, p10, p11) = (a0 * b0, a0 * b1, a1 * b0, a1 * b1);
        // Three terms below 2^32: no overflow.
        let mid = (p00 >> 32) + (p01 & LOW32) + (p10 & LOW32);
        // p11 <= (2^32 - 1)^2 and the three carries are below 2^32 each:
        // the sum is the high half of a product, below 2^64.
        Self {
            hi: p11 + (p01 >> 32) + (p10 >> 32) + (mid >> 32),
            // The two parts have no bit in common.
            lo: (mid << 32) + (p00 & LOW32),
        }
    }

    /// `self + rhs`, modulo 2^128.
    pub(crate) const fn add(self, rhs: Self) -> Self {
        let (lo, carry) = self.lo.overflowing_add(rhs.lo);
        Self {
            hi: self.hi.wrapping_add(rhs.hi).wrapping_add(carry as u64),
            lo,
        }
    }

    /// `self - rhs`, modulo 2^128.
    pub(crate) const fn sub(self, rhs: Self) -> Self {
        let (lo, borrow) = self.lo.overflowing_sub(rhs.lo);
        Self {
            hi: self.hi.wrapping_sub(rhs.hi).wrapping_sub(borrow as u64),
            lo,
        }
    }

    /// `floor(self / 2^n)`; zero for `n >= 128`.
    #[expect(
        clippy::arithmetic_side_effects,
        reason = "0 < n < 64 in the first branch, where the two parts have no bit in common; n >= 64 in the second"
    )]
    pub(crate) const fn shr(self, n: u32) -> Self {
        if n == 0 {
            self
        } else if n < 64 {
            Self {
                hi: self.hi >> n,
                // The two parts have no bit in common.
                lo: (self.lo >> n) + (self.hi << (64 - n)),
            }
        } else if n < 128 {
            Self {
                hi: 0,
                lo: self.hi >> (n - 64),
            }
        } else {
            Self { hi: 0, lo: 0 }
        }
    }

    /// `self * 2^n`, modulo 2^128; zero for `n >= 128`.
    #[expect(
        clippy::arithmetic_side_effects,
        reason = "0 < n < 64 in the first branch, where the two parts have no bit in common; n >= 64 in the second"
    )]
    pub(crate) const fn shl(self, n: u32) -> Self {
        if n == 0 {
            self
        } else if n < 64 {
            Self {
                // The two parts have no bit in common.
                hi: (self.hi << n) + (self.lo >> (64 - n)),
                lo: self.lo << n,
            }
        } else if n < 128 {
            Self {
                hi: self.lo << (n - 64),
                lo: 0,
            }
        } else {
            Self { hi: 0, lo: 0 }
        }
    }

    /// `floor(self * rhs / 2^n)` modulo 2^128, for `n` in `1..=127`: the
    /// 256-bit product from four 64-bit by 64-bit products, then the shift.
    /// The result is exact when it is below 2^128.
    ///
    /// Always inlined: every caller gives the shift as a constant, and the
    /// two shifts of 128 bits by a count read at run time cost more than
    /// the four products.
    #[expect(
        clippy::arithmetic_side_effects,
        reason = "n is in 1..=127 by the precondition"
    )]
    #[inline(always)]
    pub(crate) const fn mul_shr(self, rhs: Self, n: u32) -> Self {
        let ll = Self::mul(self.lo, rhs.lo);
        let lh = Self::mul(self.lo, rhs.hi);
        let hl = Self::mul(self.hi, rhs.lo);
        let hh = Self::mul(self.hi, rhs.hi);
        // The product is hh * 2^128 + (lh + hl) * 2^64 + ll.
        let mid = lh.add(hl);
        let mid_carry = mid.lt(lh) as u64;
        let low = ll.add(Self { hi: mid.lo, lo: 0 });
        let low_carry = low.lt(ll) as u64;
        let high = hh
            .add(Self {
                hi: mid_carry,
                lo: mid.hi,
            })
            .add(Self {
                hi: 0,
                lo: low_carry,
            });
        // The two parts have no bit in common.
        high.shl(128 - n).add(low.shr(n))
    }

    /// `floor(self * r / 2^94)` for `r = r_hi * 2^64 + r_lo`, when `self` is
    /// below 2^126: the product of a 128-bit value by one of 96 bits, from
    /// twelve 32-bit products where [`mul_shr`](Self::mul_shr) takes
    /// sixteen, and with a shift that is a constant. It is
    /// `self.mul_shr(r * 2^30, 124)` whenever `r * 2^30` is below 2^128:
    /// the same integer, since the factor `2^30` leaves the quotient as it
    /// is.
    ///
    /// With `P = self * r`, `floor(P / 2^64)` is `hh * 2^64 + mid`, where
    /// `mid` adds the two cross products and the high half of the product
    /// of the low limbs; the bits of that product below 2^64 are dropped,
    /// which is the floor. Then `floor(P / 2^94)` is `hh * 2^34 +
    /// floor(mid / 2^30)`, the first term being a multiple of `2^34`.
    pub(crate) const fn mul_shr94(self, r_lo: u64, r_hi: u32) -> Self {
        let ll = Self::mul(self.lo, r_lo);
        let hl = Self::mul(self.hi, r_lo);
        let lh = Self::mul(self.lo, r_hi as u64);
        let hh = Self::mul(self.hi, r_hi as u64);
        // self.hi < 2^62: hl < 2^126, lh < 2^96 and the carried half is
        // below 2^64, so the sum is below 2^127.
        let mid = hl.add(lh).add(Self { hi: 0, lo: ll.hi });
        // P < 2^222: the quotient is below 2^128, and so are its two parts.
        hh.shl(34).add(mid.shr(30))
    }

    /// The high half of `self * rhs`, from three 64-bit by 64-bit products:
    /// `floor(self * rhs / 2^128)` less 0, 1 or 2. The product of the two
    /// low limbs is left out; it and the two truncations of the cross
    /// products are below 3 * 2^128 together.
    pub(crate) const fn mul_high(self, rhs: Self) -> Self {
        let lh = Self::mul(self.lo, rhs.hi);
        let hl = Self::mul(self.hi, rhs.lo);
        // At most the high half of the full product: no wrap.
        Self::mul(self.hi, rhs.hi)
            .add(Self { hi: 0, lo: lh.hi })
            .add(Self { hi: 0, lo: hl.hi })
    }

    /// `self < rhs`.
    pub(crate) const fn lt(self, rhs: Self) -> bool {
        self.hi < rhs.hi || (self.hi == rhs.hi && self.lo < rhs.lo)
    }

    pub(crate) const fn is_zero(self) -> bool {
        self.hi == 0 && self.lo == 0
    }

    /// `self / 2^n` rounded per `mode`, for any `n`. The value is
    /// non-negative, so `Trunc` is `Floor` and "away from zero" is "up".
    /// Precondition: the result is below 2^128 (true whenever `n >= 1`).
    #[expect(
        clippy::arithmetic_side_effects,
        reason = "n is in 1..=128 where it is subtracted"
    )]
    pub(crate) const fn shr_round(self, n: u32, mode: Rounding) -> Self {
        if n == 0 {
            return self;
        }
        // self / 2^(n-1): its last bit is the first one dropped, the half
        // step; `rest` tells whether a lower bit is set.
        let (t, rest) = if n > 128 {
            // The half step 2^(n-1) is above every 128-bit value.
            (Self { hi: 0, lo: 0 }, !self.is_zero())
        } else {
            (self.shr(n - 1), !self.shl(129 - n).is_zero())
        };
        let half = t.lo & 1 == 1;
        let q = t.shr(1);
        let up = match mode {
            Rounding::Floor | Rounding::Trunc => false,
            Rounding::Ceil => half || rest,
            Rounding::NearestTiesAway | Rounding::NearestTiesUp => half,
            Rounding::NearestTiesEven => half && (rest || q.lo & 1 == 1),
        };
        if up { q.add(Self::ONE) } else { q }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn wide(x: u128) -> U128 {
        U128 {
            hi: (x >> 64) as u64,
            lo: x as u64,
        }
    }

    const fn narrow(x: U128) -> u128 {
        ((x.hi as u128) << 64) | x.lo as u128
    }

    /// Operands that exercise every carry: limbs of all zeros, all ones, a
    /// single bit at each end, and mixed patterns.
    const EDGES: [u64; 12] = [
        0,
        1,
        2,
        0xffff_ffff,
        0x1_0000_0000,
        0x1_0000_0001,
        0x8000_0000_0000_0000,
        0xffff_ffff_0000_0000,
        0xffff_ffff_ffff_fffe,
        u64::MAX,
        0x0123_4567_89ab_cdef,
        0xfedc_ba98_7654_3210,
    ];

    /// The wide product against big-integer arithmetic, on the carry
    /// patterns and on random operands, for every shift.
    #[test]
    fn mul_shr_is_the_shifted_product() {
        use crate::big::Big;
        let big = |x: U128| Big(std::vec![x.lo, x.hi]);
        let check = |a: U128, b: U128, n: u32| {
            let want = big(a).mul(&big(b)).shr(n).low_u128();
            assert_eq!(narrow(a.mul_shr(b, n)), want, "{a:?} * {b:?} >> {n}");
        };
        for ah in EDGES {
            for al in [0, 1, u64::MAX, 0x0123_4567_89ab_cdef] {
                for bh in EDGES {
                    for bl in [0, 1, u64::MAX, 0xfedc_ba98_7654_3210] {
                        for n in [1, 4, 63, 64, 65, 124, 127] {
                            check(U128 { hi: ah, lo: al }, U128 { hi: bh, lo: bl }, n);
                        }
                    }
                }
            }
        }
        let mut x = 0x9e37_79b9_7f4a_7c15u64;
        let mut next = || {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            x
        };
        for _ in 0..20_000 {
            let a = U128 {
                hi: next(),
                lo: next(),
            };
            let b = U128 {
                hi: next(),
                lo: next(),
            };
            check(a, b, 1 + (next() % 127) as u32);
        }
    }

    /// The narrow product against big-integer arithmetic and against the
    /// full one it replaces, on the carry patterns and on random operands.
    #[test]
    fn mul_shr94_is_the_shifted_product() {
        use crate::big::Big;
        let big = |x: U128| Big(std::vec![x.lo, x.hi]);
        let check = |a: U128, r_lo: u64, r_hi: u32| {
            let r = U128 {
                hi: r_hi as u64,
                lo: r_lo,
            };
            let want = big(a).mul(&big(r)).shr(94).low_u128();
            let got = a.mul_shr94(r_lo, r_hi);
            assert_eq!(narrow(got), want, "{a:?} * {r:?} >> 94");
            // The same as the full product of the multiplier shifted by 30
            // bits, when that fits.
            if r_hi >> 2 == 0 {
                assert_eq!(got, a.mul_shr(r.shl(30), 124), "{a:?} * {r:?}");
            }
        };
        let top = (1u64 << 62) - 1;
        for ah in [
            0,
            1,
            2,
            0xffff_ffff,
            1 << 32,
            1 << 61,
            top - 1,
            top,
            0x0123_4567_89ab_cdef,
        ] {
            for al in EDGES {
                for r_lo in EDGES {
                    for r_hi in [0, 1, 3, 4, 0x7_ffff, 0x8_0000, 0xffff, 1 << 31, u32::MAX] {
                        check(U128 { hi: ah, lo: al }, r_lo, r_hi);
                    }
                }
            }
        }
        // The largest operands: the quotient is just below 2^128.
        let most = U128 {
            hi: top,
            lo: u64::MAX,
        }
        .mul_shr94(u64::MAX, u32::MAX);
        assert_eq!(most.hi >> 60, 15);
        // A single unit, and the first product that reaches one.
        assert_eq!(
            U128::ONE.mul_shr94(u64::MAX, 0x3fff_ffff),
            U128 { hi: 0, lo: 0 }
        );
        assert_eq!(U128::ONE.mul_shr94(0, 0x4000_0000), U128::ONE);
        assert_eq!(
            U128 { hi: 1, lo: 0 }.mul_shr94(1 << 30, 0),
            U128::ONE,
            "2^64 * 2^30"
        );
        let mut x = 0x2545_f491_4f6c_dd1du64;
        let mut next = || {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            x
        };
        for _ in 0..200_000 {
            let a = U128 {
                hi: next() >> 2,
                lo: next(),
            };
            let s = next();
            check(a, next(), (next() >> 32) as u32 >> (s % 32));
            check(a.shr((s >> 8) as u32 % 126), next(), (next() >> 45) as u32);
        }
    }

    /// The three-product high half against big-integer arithmetic, on the
    /// carry patterns and on random operands: the true high half less 0, 1
    /// or 2, and each of the three occurs.
    #[test]
    fn mul_high_is_the_high_half_less_at_most_two() {
        use crate::big::Big;
        let big = |x: U128| Big(std::vec![x.lo, x.hi]);
        let (mut exact, mut one, mut two) = (false, false, false);
        let mut check = |a: U128, b: U128| {
            let want = big(a).mul(&big(b)).shr(128).low_u128();
            let got = narrow(a.mul_high(b));
            assert!(got <= want && want - got <= 2, "{a:?} * {b:?}");
            match want - got {
                0 => exact = true,
                1 => one = true,
                _ => two = true,
            }
        };
        for ah in EDGES {
            for al in EDGES {
                for bh in EDGES {
                    for bl in EDGES {
                        check(U128 { hi: ah, lo: al }, U128 { hi: bh, lo: bl });
                    }
                }
            }
        }
        let mut x = 0x9e37_79b9_7f4a_7c15u64;
        let mut next = || {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            x
        };
        for _ in 0..20_000 {
            let a = U128 {
                hi: next(),
                lo: next(),
            };
            let b = U128 {
                hi: next(),
                lo: next(),
            };
            check(a, b);
        }
        assert!(exact && one && two);
        // Exact when the low limbs are zero.
        let a = U128 { hi: 3 << 60, lo: 0 };
        let b = U128 { hi: 5 << 59, lo: 0 };
        assert_eq!(narrow(a.mul_high(b)), 15 << 119);
    }

    #[test]
    fn mul_is_exact() {
        for a in EDGES {
            for b in EDGES {
                assert_eq!(
                    narrow(U128::mul(a, b)),
                    a as u128 * b as u128,
                    "{a:#x} * {b:#x}"
                );
            }
        }
        // A deterministic sample of full-width and short operands. The
        // solver cannot prove the equivalence of the two multipliers, so
        // this test is the evidence for the product.
        let mut state = 0x1234_5678_9abc_def0u64;
        let mut next = || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };
        for _ in 0..200_000 {
            let a = next() >> (next() % 64);
            let b = next() >> (next() % 64);
            assert_eq!(narrow(U128::mul(a, b)), a as u128 * b as u128);
        }
    }

    #[test]
    fn add_sub_wrap() {
        for a in EDGES {
            for b in EDGES {
                for c in EDGES {
                    let x = ((a as u128) << 64) | b as u128;
                    let y = ((c as u128) << 64) | a as u128;
                    assert_eq!(narrow(wide(x).add(wide(y))), x.wrapping_add(y));
                    assert_eq!(narrow(wide(x).sub(wide(y))), x.wrapping_sub(y));
                    assert_eq!(wide(x).lt(wide(y)), x < y);
                }
            }
        }
    }

    #[test]
    fn shifts() {
        for a in EDGES {
            for b in EDGES {
                let x = ((a as u128) << 64) | b as u128;
                for n in 0..140 {
                    let (r, l) = if n < 128 { (x >> n, x << n) } else { (0, 0) };
                    assert_eq!(narrow(wide(x).shr(n)), r, "{x:#x} >> {n}");
                    assert_eq!(narrow(wide(x).shl(n)), l, "{x:#x} << {n}");
                }
            }
        }
    }

    /// The rounded shift as it was before it read the half step from one
    /// bit: the remainder by a subtraction, compared with the half step.
    fn shr_round_by_the_remainder(x: U128, n: u32, mode: Rounding) -> U128 {
        let q = x.shr(n);
        let rem = x.sub(q.shl(n));
        if rem.is_zero() {
            return q;
        }
        let up = match mode {
            Rounding::Floor | Rounding::Trunc => false,
            Rounding::Ceil => true,
            _ if n > 128 => false,
            _ => {
                let half = U128::ONE.shl(n - 1);
                if rem.lt(half) {
                    false
                } else if half.lt(rem) {
                    true
                } else {
                    !matches!(mode, Rounding::NearestTiesEven) || q.lo & 1 == 1
                }
            }
        };
        if up { q.add(U128::ONE) } else { q }
    }

    /// The rounded shift is the one of the remainder, in every mode, for
    /// every shift from 0 to 140 of values built to end on a tie, beside a
    /// tie, on an exact quotient and anywhere.
    #[test]
    fn shr_round_is_the_one_of_the_remainder() {
        use Rounding::*;
        let mut x = 0x9e37_79b9_7f4a_7c15u64;
        let mut next = || {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            x
        };
        let mut moved = [false; 6];
        for n in 0..=140u32 {
            let mut values = std::vec![0u128, 1, 2, 3, u128::MAX, u128::MAX - 1, 1 << 127];
            for _ in 0..200 {
                let v = (next() as u128) << 64 | next() as u128;
                let v = v >> (next() % 128);
                values.push(v);
                if (1..=128).contains(&n) {
                    // The bits below the cut: zero, a half, a half and
                    // one more or one less.
                    let high = if n == 128 { 0 } else { (v >> n) << n };
                    let half = 1u128 << (n - 1);
                    values.extend([high, high | half, high | half | 1, high | (half - 1)]);
                }
            }
            for v in values {
                for (mode, moved) in [
                    Floor,
                    Ceil,
                    Trunc,
                    NearestTiesAway,
                    NearestTiesEven,
                    NearestTiesUp,
                ]
                .into_iter()
                .zip(&mut moved)
                {
                    let want = shr_round_by_the_remainder(wide(v), n, mode);
                    assert_eq!(wide(v).shr_round(n, mode), want, "{v:#x} >> {n} {mode:?}");
                    *moved |= narrow(want) != narrow(wide(v).shr(n));
                }
            }
        }
        // Floor and Trunc never round up; the four others did.
        assert_eq!(moved, [false, true, false, true, true, true]);
    }

    #[test]
    fn shr_round_table() {
        use Rounding::*;
        // (value, shift, [Floor, Ceil, Trunc, TiesAway, TiesEven, TiesUp])
        let rows: [(u128, u32, [u128; 6]); 12] = [
            (0, 5, [0; 6]),
            (40, 3, [5; 6]),                           // exact
            (41, 3, [5, 6, 5, 5, 5, 5]),               // 5.125
            (44, 3, [5, 6, 5, 6, 6, 6]),               // 5.5: tie, 5 is odd
            (52, 3, [6, 7, 6, 7, 6, 7]),               // 6.5: tie, 6 is even
            (47, 3, [5, 6, 5, 6, 6, 6]),               // 5.875
            (1, 1, [0, 1, 0, 1, 0, 1]),                // 0.5
            (1, 2, [0, 1, 0, 0, 0, 0]),                // 0.25
            (7, 0, [7; 6]),                            // no shift
            (3 << 100, 101, [1, 2, 1, 2, 2, 2]),       // 1.5 across the halves
            ((1 << 127) + 1, 128, [0, 1, 0, 1, 1, 1]), // just above a half
            (u128::MAX, 129, [0, 1, 0, 0, 0, 0]),      // below a quarter
        ];
        for (x, n, want) in rows {
            for (mode, w) in [
                Floor,
                Ceil,
                Trunc,
                NearestTiesAway,
                NearestTiesEven,
                NearestTiesUp,
            ]
            .into_iter()
            .zip(want)
            {
                assert_eq!(
                    narrow(wide(x).shr_round(n, mode)),
                    w,
                    "{x:#x} >> {n} {mode:?}"
                );
            }
        }
        // An exact half across the limb boundary, and at the top.
        assert_eq!(narrow(wide(1 << 63).shr_round(64, NearestTiesEven)), 0);
        assert_eq!(narrow(wide(1 << 63).shr_round(64, NearestTiesAway)), 1);
        assert_eq!(narrow(wide(3 << 63).shr_round(64, NearestTiesEven)), 2);
        assert_eq!(narrow(wide(1 << 127).shr_round(128, NearestTiesUp)), 1);
        assert_eq!(narrow(wide(1 << 127).shr_round(128, NearestTiesEven)), 0);
    }
}
