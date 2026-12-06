//! A high-precision reference for the exponential functions, independent of
//! the library: unsigned big integers used as fixed-point reals with
//! [`FRAC`] fractional bits, logarithm constants from `atanh` series, and
//! the exponential from its Taylor series. No table, no polynomial fit and
//! no base-2 logarithm constant is shared with the implementation.

#![allow(dead_code)]

use std::cmp::Ordering;
use std::sync::OnceLock;
use std::vec::Vec;

/// Fractional bits of the fixed-point reals. Every function below is
/// accurate to better than 2^-200 (relative).
pub const FRAC: u32 = 256;

/// An unsigned integer, little-endian 64-bit limbs, no leading zero limb.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Big(Vec<u64>);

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
    let l2 = ln2();
    // |y| = |raw| * ln(base) / den.
    let ln_base = match base {
        Base::Two => l2.clone(),
        Base::E => Big::real(1),
        Base::Ten => ln10(),
    };
    let y = ln_base.mul_u64(raw.unsigned_abs()).div_u64(den);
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
    let (neg_shift, r) = if raw >= 0 {
        (false, r)
    } else if r.is_zero() {
        (true, r)
    } else {
        (true, l2.sub(&r))
    };
    let n = if raw < 0 && !r.is_zero() { n + 1 } else { n };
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
