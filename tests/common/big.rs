//! A high-precision reference for the faithful functions, independent of
//! the library: unsigned big integers used as fixed-point reals with
//! [`FRAC`] fractional bits, the exponential, the sine, the cosine and the
//! arctangent from their Taylor series, the logarithm from the `atanh`
//! series, pi from Machin's formula, and a change of base by a reciprocal
//! from Newton's iteration. No table, no polynomial fit and no constant is
//! shared with the implementation.

#![allow(
    dead_code,
    reason = "shared by the unit tests and the integration tests: each uses a part"
)]

use std::cmp::Ordering;
use std::sync::OnceLock;
use std::vec::Vec;

/// Fractional bits of the fixed-point reals. Every function below is
/// accurate to better than 2^-200 (relative).
pub const FRAC: u32 = 256;

/// An unsigned integer, little-endian 64-bit limbs, no leading zero limb.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Big(pub Vec<u64>);

impl Big {
    pub fn zero() -> Self {
        Big(Vec::new())
    }

    pub fn from_u64(x: u64) -> Self {
        Big(if x == 0 { Vec::new() } else { std::vec![x] })
    }

    /// The real number `x`, as a fixed-point value.
    pub fn real(x: u64) -> Self {
        Big::from_u64(x).shl(FRAC)
    }

    fn trim(mut self) -> Self {
        while self.0.last() == Some(&0) {
            self.0.pop();
        }
        self
    }

    pub fn is_zero(&self) -> bool {
        self.0.is_empty()
    }

    pub fn add(&self, rhs: &Big) -> Big {
        let mut out = Vec::new();
        let mut carry = 0u128;
        for i in 0..self.0.len().max(rhs.0.len()) {
            let s =
                carry + *self.0.get(i).unwrap_or(&0) as u128 + *rhs.0.get(i).unwrap_or(&0) as u128;
            out.push(s as u64);
            carry = s >> 64;
        }
        out.push(carry as u64);
        Big(out).trim()
    }

    /// `self - rhs`; panics if `rhs > self`.
    pub fn sub(&self, rhs: &Big) -> Big {
        assert!(self.cmp(rhs) != Ordering::Less, "Big::sub underflow");
        let mut out = Vec::new();
        let mut borrow = 0i128;
        for i in 0..self.0.len() {
            let d = self.0[i] as i128 - *rhs.0.get(i).unwrap_or(&0) as i128 - borrow;
            out.push(d as u64);
            borrow = (d < 0) as i128;
        }
        Big(out).trim()
    }

    pub fn mul(&self, rhs: &Big) -> Big {
        let mut out = std::vec![0u64; self.0.len() + rhs.0.len() + 1];
        for (i, &a) in self.0.iter().enumerate() {
            let mut carry = 0u128;
            for (j, &b) in rhs.0.iter().enumerate() {
                let s = out[i + j] as u128 + a as u128 * b as u128 + carry;
                out[i + j] = s as u64;
                carry = s >> 64;
            }
            out[i + rhs.0.len()] = carry as u64;
        }
        Big(out).trim()
    }

    pub fn mul_u64(&self, x: u64) -> Big {
        self.mul(&Big::from_u64(x))
    }

    /// `floor(self / x)`.
    pub fn div_u64(&self, x: u64) -> Big {
        let mut out = std::vec![0u64; self.0.len()];
        let mut rem = 0u128;
        for i in (0..self.0.len()).rev() {
            let cur = (rem << 64) | self.0[i] as u128;
            out[i] = (cur / x as u128) as u64;
            rem = cur % x as u128;
        }
        Big(out).trim()
    }

    pub fn shl(&self, n: u32) -> Big {
        let (limbs, bits) = ((n / 64) as usize, n % 64);
        let mut out = std::vec![0u64; limbs];
        let mut carry = 0u64;
        for &a in &self.0 {
            out.push(if bits == 0 { a } else { (a << bits) | carry });
            carry = if bits == 0 { 0 } else { a >> (64 - bits) };
        }
        out.push(carry);
        Big(out).trim()
    }

    /// `floor(self / 2^n)`.
    pub fn shr(&self, n: u32) -> Big {
        let (limbs, bits) = ((n / 64) as usize, n % 64);
        let mut out = Vec::new();
        for i in limbs..self.0.len() {
            let hi = *self.0.get(i + 1).unwrap_or(&0);
            out.push(if bits == 0 {
                self.0[i]
            } else {
                (self.0[i] >> bits) | (hi << (64 - bits))
            });
        }
        Big(out).trim()
    }

    pub fn cmp(&self, rhs: &Big) -> Ordering {
        self.0
            .len()
            .cmp(&rhs.0.len())
            .then_with(|| self.0.iter().rev().cmp(rhs.0.iter().rev()))
    }

    /// The product of two fixed-point reals, truncated.
    pub fn mul_real(&self, rhs: &Big) -> Big {
        self.mul(rhs).shr(FRAC)
    }

    /// `|self - rhs|`.
    pub fn abs_diff(&self, rhs: &Big) -> Big {
        if self.cmp(rhs) == Ordering::Less {
            rhs.sub(self)
        } else {
            self.sub(rhs)
        }
    }

    /// The low 128 bits (the whole value when it is below 2^128).
    pub fn low_u128(&self) -> u128 {
        *self.0.first().unwrap_or(&0) as u128 | (*self.0.get(1).unwrap_or(&0) as u128) << 64
    }

    pub fn bits(&self) -> u32 {
        match self.0.last() {
            None => 0,
            Some(top) => self.0.len() as u32 * 64 - top.leading_zeros(),
        }
    }
}

/// `2 * atanh(1/n) = ln((n + 1) / (n - 1))`, from the series
/// `2 * sum 1 / ((2k + 1) * n^(2k + 1))`.
fn two_atanh_inv(n: u64) -> Big {
    let mut power = Big::real(2).div_u64(n);
    let mut sum = Big::zero();
    let mut k = 0u64;
    while !power.is_zero() {
        sum = sum.add(&power.div_u64(2 * k + 1));
        power = power.div_u64(n * n);
        k += 1;
    }
    sum
}

/// `ln 2 = 2 atanh(1/3)`.
pub fn ln2() -> Big {
    static LN2: OnceLock<Big> = OnceLock::new();
    LN2.get_or_init(|| two_atanh_inv(3)).clone()
}

/// `ln 10 = 3 ln 2 + ln(10/8) = 3 ln 2 + 2 atanh(1/9)`.
pub fn ln10() -> Big {
    static LN10: OnceLock<Big> = OnceLock::new();
    LN10.get_or_init(|| ln2().mul_u64(3).add(&two_atanh_inv(9)))
        .clone()
}

/// `e^r` for a fixed-point real `r >= 0` of moderate size, by Taylor series.
pub fn exp_real(r: &Big) -> Big {
    let mut term = Big::real(1);
    let mut sum = Big::zero();
    let mut n = 0u64;
    while !term.is_zero() {
        sum = sum.add(&term);
        n += 1;
        term = term.mul_real(r).div_u64(n);
    }
    sum
}

/// The base of an exponential.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Base {
    Two,
    E,
    Ten,
}

/// `base^(raw / den) * scale` as a fixed-point real, for `den` and `scale`
/// positive. Exponents far outside the range of interest are clamped: the
/// result is then zero, or above 2^64.
pub fn exp_ref(base: Base, raw: i64, den: u64, scale: u64) -> Big {
    // |y| = |raw| * ln(base) / den.
    let ln_base = match base {
        Base::Two => ln2(),
        Base::E => Big::real(1),
        Base::Ten => ln10(),
    };
    let y = ln_base.mul_u64(raw.unsigned_abs()).div_u64(den);
    exp_signed(raw < 0, &y, scale)
}

/// `e^y * scale` (or `e^-y * scale` with `neg`) as a fixed-point real, for
/// `y >= 0`, with the clamping of [`exp_ref`].
pub fn exp_signed(neg: bool, y: &Big, scale: u64) -> Big {
    let l2 = ln2();
    let y = y.clone();
    // y = n * ln 2 + r with r in [0, ln 2): e^y = 2^n * e^r. For a negative
    // exponent, -y = -(n + 1) * ln 2 + (ln 2 - r).
    let n = {
        // n = floor(y / ln 2), found by bisection on n * ln 2 <= y.
        let (mut lo, mut hi) = (0u64, 1u64 << 40);
        while hi - lo > 1 {
            let mid = lo + (hi - lo) / 2;
            if l2.mul_u64(mid).cmp(&y) == Ordering::Greater {
                hi = mid;
            } else {
                lo = mid;
            }
        }
        lo
    };
    let r = y.sub(&l2.mul_u64(n));
    let (neg_shift, r) = if !neg {
        (false, r)
    } else if r.is_zero() {
        (true, r)
    } else {
        (true, l2.sub(&r))
    };
    let n = if neg && !r.is_zero() { n + 1 } else { n };
    let v = exp_real(&r).mul_u64(scale);
    if neg_shift {
        if n > 600 {
            Big::zero()
        } else {
            v.shr(n as u32)
        }
    } else {
        v.shl(n.min(100) as u32)
    }
}

/// `ln(a)` for an integer `a >= 1`: with `a = 2^e * m`, `m` in `[1, 2)`,
/// `ln(a) = e * ln 2 + 2 * atanh((m - 1) / (m + 1))`, the last term from
/// its series in `z = (a - 2^e) / (a + 2^e) < 1/3`.
pub fn ln_int(a: u64) -> Big {
    assert!(a >= 1);
    let e = a.ilog2();
    if a.is_power_of_two() {
        // Exact, and 2^63 is beyond the series below.
        return ln2().mul_u64(e as u64);
    }
    let p = a as u128 - (1u128 << e);
    let q = a as u128 + (1u128 << e);
    assert!(q < 1 << 64, "argument too large for the reference");
    let z = Big::real(p as u64).div_u64(q as u64);
    let z2 = z.mul_real(&z);
    let mut power = z.mul_u64(2);
    let mut sum = Big::zero();
    let mut k = 0u64;
    while !power.is_zero() {
        sum = sum.add(&power.div_u64(2 * k + 1));
        power = power.mul_real(&z2);
        k += 1;
    }
    ln2().mul_u64(e as u64).add(&sum)
}

/// `1 / x` for a fixed-point real `x` in `[1/2, 4]`, by Newton's iteration
/// `y <- y * (2 - x * y)` from a 60-bit estimate.
pub fn recip_real(x: &Big) -> Big {
    // x * 2^60 is at most 2^62: the quotient 2^120 / it is 1/x * 2^60.
    let top = x.shr(FRAC - 60).low_u128();
    let mut y = Big::from_u64(((1u128 << 120) / top) as u64).shl(FRAC - 60);
    for _ in 0..8 {
        // The estimate may sit a hair above 1/x: x * y is then above 1 but
        // far below 2.
        y = y.mul_real(&Big::real(2).sub(&x.mul_real(&y)));
    }
    y
}

/// `1 / ln(base)`.
pub fn inv_ln(base: Base) -> Big {
    static INV: OnceLock<[Big; 2]> = OnceLock::new();
    let [two, ten] = INV.get_or_init(|| [recip_real(&ln2()), recip_real(&ln10())]);
    match base {
        Base::Two => two.clone(),
        Base::E => Big::real(1),
        Base::Ten => ten.clone(),
    }
}

/// `log_base(raw / den) * scale` as a sign (`true` for negative) and a
/// fixed-point magnitude, for `raw`, `den` and `scale` positive.
pub fn log_ref(base: Base, raw: u64, den: u64, scale: u64) -> (bool, Big) {
    let (num, den) = (ln_int(raw), ln_int(den));
    let neg = num.cmp(&den) == Ordering::Less;
    let ln = num.abs_diff(&den);
    (neg, ln.mul_real(&inv_ln(base)).mul_u64(scale))
}

/// `x * 2^bits` rounded to the nearest integer, for a fixed-point real.
pub fn round_at(x: &Big, bits: u32) -> u128 {
    x.add(&Big::from_u64(1).shl(FRAC - bits - 1))
        .shr(FRAC - bits)
        .low_u128()
}

/// `|a / den|^n * scale` as a fixed-point real, for `a`, `den` and `scale`
/// positive and any `n`, with the clamping of [`exp_ref`]: a result far
/// below one step is zero, one far above the range is above 2^64.
pub fn pow_ref(a: u64, den: u64, n: i64, scale: u64) -> Big {
    powr_ref(a, den, n, 1, scale)
}

/// `|a / den|^(n / m) * scale`, as [`pow_ref`], for `m` positive.
pub fn powr_ref(a: u64, den: u64, n: i64, m: u64, scale: u64) -> Big {
    let (num, den) = (ln_int(a), ln_int(den));
    let below_one = num.cmp(&den) == Ordering::Less;
    // |y ln x|, bounded to keep the reduction of exp_signed short.
    let y = num.abs_diff(&den).mul_u64(n.unsigned_abs()).div_u64(m);
    let y = if y.cmp(&Big::real(1 << 20)) == Ordering::Greater {
        Big::real(1 << 20)
    } else {
        y
    };
    exp_signed(below_one != (n < 0), &y, scale)
}

/// `atan(1 / n)` for an integer `n >= 2`, from the alternating series
/// `sum (-1)^k / ((2k + 1) n^(2k + 1))`.
fn atan_inv(n: u64) -> Big {
    let mut power = Big::real(1).div_u64(n);
    let (mut plus, mut minus) = (Big::zero(), Big::zero());
    let mut k = 0u64;
    while !power.is_zero() {
        let term = power.div_u64(2 * k + 1);
        if k.is_multiple_of(2) {
            plus = plus.add(&term);
        } else {
            minus = minus.add(&term);
        }
        power = power.div_u64(n * n);
        k += 1;
    }
    plus.sub(&minus)
}

/// `pi = 16 atan(1/5) - 4 atan(1/239)` (Machin).
pub fn pi() -> Big {
    static PI: OnceLock<Big> = OnceLock::new();
    PI.get_or_init(|| atan_inv(5).mul_u64(16).sub(&atan_inv(239).mul_u64(4)))
        .clone()
}

/// `sin(r)` and `cos(r)` for a fixed-point real `r` in `[0, 2]`, by Taylor
/// series.
pub fn sin_cos_real(r: &Big) -> (Big, Big) {
    // term = r^n / n!; the sine takes the odd ones and the cosine the even
    // ones, with alternating signs.
    let mut term = Big::real(1);
    let mut sums = [Big::zero(), Big::zero(), Big::zero(), Big::zero()];
    let mut n = 0u64;
    while !term.is_zero() {
        sums[(n % 4) as usize] = sums[(n % 4) as usize].add(&term);
        n += 1;
        term = term.mul_real(r).div_u64(n);
    }
    (sums[1].sub(&sums[3]), sums[0].sub(&sums[2]))
}

/// `sin(raw / den) * scale` or, with `cosine`, `cos(raw / den) * scale`:
/// whether it is negative, and its magnitude as a fixed-point real.
pub fn sin_cos_ref(raw: i64, den: u64, scale: u64, cosine: bool) -> (bool, Big) {
    let x = Big::real(raw.unsigned_abs()).div_u64(den);
    let half_pi = pi().shr(1);
    // k = floor(x / (pi / 2)), from an estimate corrected by one either
    // way.
    let mut k = x.mul_real(&recip_real(&half_pi)).shr(FRAC).low_u128() as u64;
    if half_pi.mul_u64(k).cmp(&x) == Ordering::Greater {
        k -= 1;
    }
    if half_pi.mul_u64(k + 1).cmp(&x) != Ordering::Greater {
        k += 1;
    }
    let r = x.sub(&half_pi.mul_u64(k));
    assert!(r.cmp(&half_pi) == Ordering::Less);
    let (sin, cos) = sin_cos_real(&r);
    // cos(x) = sin(x + pi / 2); by quarter turns: sin, cos, -sin, -cos.
    let quarter = (k + cosine as u64) % 4;
    let magnitude = if quarter.is_multiple_of(2) { sin } else { cos };
    let negative = (quarter >= 2) != (!cosine && raw < 0);
    (negative && !magnitude.is_zero(), magnitude.mul_u64(scale))
}

/// `sin(2 pi raw / den) * scale` or, with `cosine`, the cosine: the angle
/// `raw / den` is in turns. Whether the result is negative, and its
/// magnitude as a fixed-point real, exact at a whole number of quarter
/// turns.
pub fn sin_cos_turns_ref(raw: i64, den: u64, scale: u64, cosine: bool) -> (bool, Big) {
    // The angle in quarter turns, less its whole turns: k + r / den.
    let m = raw.unsigned_abs() as u128 * 4 % (den as u128 * 4);
    let (k, r) = ((m / den as u128) as u64, (m % den as u128) as u64);
    let angle = Big::real(r).div_u64(den).mul_real(&pi().shr(1));
    let (sin, cos) = sin_cos_real(&angle);
    // cos(x) = sin(x + pi / 2); by quarter turns: sin, cos, -sin, -cos.
    let quarter = (k + cosine as u64) % 4;
    let magnitude = if quarter.is_multiple_of(2) { sin } else { cos };
    let negative = (quarter >= 2) != (!cosine && raw < 0);
    (negative && !magnitude.is_zero(), magnitude.mul_u64(scale))
}

/// `atan(u)` for a fixed-point real `u` below one, from the alternating
/// series `sum (-1)^k u^(2k + 1) / (2k + 1)`.
fn atan_series(u: &Big) -> Big {
    let square = u.mul_real(u);
    let mut power = u.clone();
    let (mut plus, mut minus) = (Big::zero(), Big::zero());
    let mut k = 0u64;
    while !power.is_zero() {
        let term = power.div_u64(2 * k + 1);
        if k.is_multiple_of(2) {
            plus = plus.add(&term);
        } else {
            minus = minus.add(&term);
        }
        power = power.mul_real(&square);
        k += 1;
    }
    plus.sub(&minus)
}

/// `atan(i / 8)` for `i` in `0..=8`.
fn atan_eighths() -> Vec<Big> {
    static TABLE: OnceLock<Vec<Big>> = OnceLock::new();
    TABLE
        .get_or_init(|| {
            let mut t: Vec<Big> = (0..8u64)
                .map(|i| atan_series(&Big::real(i).div_u64(8)))
                .collect();
            t.push(pi().shr(2));
            t
        })
        .clone()
}

/// `atan(n / d)` for `n <= d`, `d` in `1..=2^35`: a rotation by the nearest
/// `atan(i / 8)`, then the series for a rest of at most 1/16.
pub fn atan_ratio(n: u64, d: u64) -> Big {
    assert!(n <= d && d != 0);
    let i = (n as u128 * 16 / d as u128).div_ceil(2) as u64;
    let (a, b) = (8 * n as u128, i as u128 * d as u128);
    let den = (8 * d as u128 + i as u128 * n as u128) as u64;
    let rest = atan_series(&Big::real(a.abs_diff(b) as u64).div_u64(den));
    let table = atan_eighths();
    if a < b {
        table[i as usize].sub(&rest)
    } else {
        table[i as usize].add(&rest)
    }
}

/// `atan2(y, x) * scale`: whether it is negative, and its magnitude as a
/// fixed-point real. Not both zero.
pub fn atan2_ref(y: i64, x: i64, scale: u64) -> (bool, Big) {
    let (ay, ax) = (y.unsigned_abs(), x.unsigned_abs());
    assert!(ay != 0 || ax != 0);
    // The angle of (|x|, |y|), in [0, pi / 2].
    let first = if ay <= ax {
        atan_ratio(ay, ax)
    } else {
        pi().shr(1).sub(&atan_ratio(ax, ay))
    };
    let angle = if x < 0 { pi().sub(&first) } else { first };
    (y < 0, angle.mul_u64(scale))
}

/// `atan(n / d)` for `n <= d` and any `d` above zero: as [`atan_ratio`],
/// with the tangent of the rest taken by a reciprocal instead of a
/// division by a 64-bit integer, which a large `d` does not allow.
pub fn atan_ratio_wide(n: u64, d: u64) -> Big {
    assert!(n <= d && d != 0);
    let i = (n as u128 * 16 / d as u128).div_ceil(2) as u64;
    let (a, b) = (8 * n as u128, i as u128 * d as u128);
    let den = 8 * d as u128 + i as u128 * n as u128;
    let wide = |v: u128| {
        Big::from_u64((v >> 64) as u64)
            .shl(64)
            .add(&Big::from_u64(v as u64))
    };
    // Both terms of the quotient divided by 2^k, which brings the divisor
    // into [1/2, 1).
    let k = 128 - den.leading_zeros();
    let scaled = |v: u128| wide(v).shl(FRAC - k);
    let rest = atan_series(&scaled(a.abs_diff(b)).mul_real(&recip_real(&scaled(den))));
    let table = atan_eighths();
    if a < b {
        table[i as usize].sub(&rest)
    } else {
        table[i as usize].add(&rest)
    }
}

/// `atan2(y, x) * scale` for any two `i64` that are not both zero: whether
/// it is negative, and its magnitude as a fixed-point real.
pub fn atan2_ref_wide(y: i64, x: i64, scale: u64) -> (bool, Big) {
    let (ay, ax) = (y.unsigned_abs(), x.unsigned_abs());
    assert!(ay != 0 || ax != 0);
    // The angle of (|x|, |y|), in [0, pi / 2].
    let first = if ay <= ax {
        atan_ratio_wide(ay, ax)
    } else {
        pi().shr(1).sub(&atan_ratio_wide(ax, ay))
    };
    let angle = if x < 0 { pi().sub(&first) } else { first };
    (y < 0, angle.mul_u64(scale))
}

/// `mag * 180 / pi`, as a fixed-point real.
pub fn degrees_ref(mag: u64) -> Big {
    static FACTOR: OnceLock<Big> = OnceLock::new();
    FACTOR
        .get_or_init(|| recip_real(&pi()).mul_u64(180))
        .mul_u64(mag)
}

/// `mag * pi / 180`, as a fixed-point real.
pub fn radians_ref(mag: u64) -> Big {
    pi().mul_u64(mag).div_u64(180)
}

/// A fixed-point real below 2^128 as its integer part, how its fraction
/// compares with one half, and whether the fraction is zero.
pub fn split_real(x: &Big) -> (u128, Ordering, bool) {
    let int = x.shr(FRAC);
    let frac = x.sub(&int.shl(FRAC));
    let half = Big::from_u64(1).shl(FRAC - 1);
    (int.low_u128(), frac.cmp(&half), frac.is_zero())
}
