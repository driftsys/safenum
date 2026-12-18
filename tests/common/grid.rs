//! Grids of values, references and checks shared by the grid tests
//! (`tests/grid_*.rs`). Each test binary uses its own part of them.

#![allow(dead_code, unused_macros)]

use crate::big::Base;
use Rounding::*;
use safenum::{Dec32, Fx32, Rounding};

pub const MODES: [Rounding; 6] = [
    Floor,
    Ceil,
    Trunc,
    NearestTiesAway,
    NearestTiesEven,
    NearestTiesUp,
];

pub const NEAREST: [Rounding; 3] = [NearestTiesAway, NearestTiesEven, NearestTiesUp];

pub fn rnd(n: i128, d: i128, m: Rounding) -> i128 {
    assert!(d != 0);
    let (n, d) = if d < 0 { (-n, -d) } else { (n, d) };
    let f = n.div_euclid(d);
    let r = n.rem_euclid(d);
    if r == 0 {
        return f;
    }
    match m {
        Floor => f,
        Ceil => f + 1,
        Trunc => {
            if n < 0 {
                f + 1
            } else {
                f
            }
        }
        _ => {
            if 2 * r < d {
                f
            } else if 2 * r > d {
                f + 1
            } else if m == NearestTiesAway {
                if n >= 0 { f + 1 } else { f }
            } else if m == NearestTiesUp {
                f + 1
            } else if f % 2 == 0 {
                f
            } else {
                f + 1
            }
        }
    }
}

pub fn sat(x: i128) -> i32 {
    x.clamp(i32::MIN as i128, i32::MAX as i128) as i32
}

pub fn fits(x: i128) -> bool {
    x >= i32::MIN as i128 && x <= i32::MAX as i128
}

pub struct Rng(pub u64);

impl Rng {
    pub fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    pub fn i32(&mut self) -> i32 {
        let x = self.next();
        let v = (x >> 32) as i32;
        match x & 7 {
            0 => v >> 16,
            1 => v >> 24,
            2 => v >> 8,
            3 => (v >> 20).wrapping_add(i32::MAX),
            4 => (v >> 20).wrapping_add(i32::MIN),
            _ => v,
        }
    }
    pub fn i64(&mut self) -> i64 {
        let x = self.next();
        let v = self.next() as i64;
        match x & 7 {
            0 => v >> 32,
            1 => v >> 48,
            2 => v >> 16,
            3 => (v >> 50).wrapping_add(i64::MAX),
            4 => (v >> 50).wrapping_add(i64::MIN),
            _ => v,
        }
    }
}

pub fn grid() -> Vec<i32> {
    let mut v: Vec<i64> = vec![0, i32::MIN as i64, i32::MAX as i64];
    for k in 0..32 {
        let p = 1i64 << k;
        for s in [-1, 1] {
            for o in [-2, -1, 0, 1, 2] {
                v.push(s * p + o);
                v.push(s * 3 * (p / 2) + o);
            }
        }
    }
    let mut p = 1i64;
    for _ in 0..10 {
        for s in [-1, 1] {
            for o in [-1, 0, 1] {
                for mlt in [1, 2, 5, 15, 25] {
                    v.push((s * p * mlt) + o);
                    v.push(s * p * mlt / 2 + o);
                }
            }
        }
        p *= 10;
    }
    let mut out: Vec<i32> = v
        .into_iter()
        .filter(|x| fits(*x as i128))
        .map(|x| x as i32)
        .collect();
    out.sort();
    out.dedup();
    out
}

pub fn small_grid() -> Vec<i32> {
    let mut v: Vec<i64> = vec![
        0,
        1,
        -1,
        2,
        -2,
        3,
        -3,
        5,
        -5,
        7,
        -7,
        i32::MIN as i64,
        i32::MAX as i64,
        i32::MIN as i64 + 1,
        i32::MAX as i64 - 1,
    ];
    for k in [1, 7, 8, 14, 15, 16, 23, 24, 29, 30, 31] {
        let p = 1i64 << k;
        for s in [-1, 1] {
            for o in [-1, 0, 1] {
                v.push(s * p + o);
                v.push(s * 3 * (p / 2) + o)
            }
        }
    }
    for p in [10i64, 100, 1000, 100000, 1_000_000_000] {
        for s in [-1, 1] {
            for o in [-1, 0, 1] {
                v.push(s * p + o);
                v.push(s * p / 2 + o);
            }
        }
    }
    let mut out: Vec<i32> = v
        .into_iter()
        .filter(|x| fits(*x as i128))
        .map(|x| x as i32)
        .collect();
    out.sort();
    out.dedup();
    out
}

pub const N1: usize = if cfg!(debug_assertions) {
    20_000
} else {
    2_000_000
};

pub const N2: usize = if cfg!(debug_assertions) {
    3_000
} else {
    300_000
};

pub fn singles(seed: u64) -> Vec<i32> {
    let mut g = grid();
    let mut r = Rng(seed | 1);
    for _ in 0..N1 {
        g.push(r.i32());
    }
    g
}

pub fn pairs(seed: u64) -> Vec<(i32, i32)> {
    let g = small_grid();
    let mut v = Vec::new();
    for &a in &g {
        for &b in &g {
            v.push((a, b));
        }
    }
    let mut r = Rng(seed | 1);
    for _ in 0..N2 {
        v.push((r.i32(), r.i32()));
    }
    v
}

macro_rules! cross2 {
    ($f:ident, [$($a:literal),*], $bs:tt) => { $( cross2!(@in $f, $a, $bs); )* };
    (@in $f:ident, $a:literal, [$($b:literal),*]) => { $( $f::<$a, $b>(); )* };
}

macro_rules! cross3 {
    ($f:ident, [$($a:literal),*], $bs:tt, $cs:tt) => { $( cross3!(@b $f, $a, $bs, $cs); )* };
    (@b $f:ident, $a:literal, [$($b:literal),*], $cs:tt) => { $( cross3!(@c $f, $a, $b, $cs); )* };
    (@c $f:ident, $a:literal, $b:literal, [$($c:literal),*]) => { $( $f::<$a, $b, $c>(); )* };
}

macro_rules! each { ($f:ident, [$($a:literal),*]) => { $( $f::<$a>(); )* }; }

pub fn p10(d: u32) -> i128 {
    10i128.pow(d)
}

pub fn p2(f: u32) -> i128 {
    1i128 << f
}

pub fn disp(r: i32, d: u32) -> String {
    let w = r as i128;
    let mag = w.abs();
    let sign = if w < 0 { "-" } else { "" };
    let int = mag / p10(d);
    let frac = mag % p10(d);
    if d == 0 {
        format!("{sign}{int}")
    } else {
        let mut fs = frac.to_string();
        while (fs.len() as u32) < d {
            fs.insert(0, '0');
        }
        format!("{sign}{int}.{fs}")
    }
}

/// The flags of a formatter on a decimal text whose plain form is `plain`.
/// Second reference: the plain text placed in the field as the standard
/// library places a string, with the sign, the zeros and the digits a
/// precision adds counted here. The width and the precision come from
/// `seed`.
pub fn flags_chk<T: std::fmt::Display>(x: &T, plain: &str, negative: bool, digits: u32, seed: u32) {
    let (w, p) = ((seed % 29) as usize, (seed % 13) as usize);
    let at = format!("{plain:?} w={w} p={p}");
    assert_eq!(format!("{x:w$}"), format!("{plain:>w$}"), "{at}");
    assert_eq!(format!("{x:>w$}"), format!("{plain:>w$}"), "{at}");
    assert_eq!(format!("{x:<w$}"), format!("{plain:<w$}"), "{at}");
    assert_eq!(format!("{x:^w$}"), format!("{plain:^w$}"), "{at}");
    assert_eq!(format!("{x:#^w$}"), format!("{plain:#^w$}"), "{at}");
    // The plus sign, for a value that is not negative.
    let signed = if negative {
        plain.to_string()
    } else {
        format!("+{plain}")
    };
    assert_eq!(format!("{x:+}"), signed, "{at}");
    assert_eq!(format!("{x:<+w$}"), format!("{signed:<w$}"), "{at}");
    // Zeros between the sign and the digits, whatever the alignment.
    let (sign, body) = signed.split_at(1);
    let zeros = "0".repeat(w.saturating_sub(signed.len()));
    assert_eq!(format!("{x:+0w$}"), format!("{sign}{zeros}{body}"), "{at}");
    let (sign, body) = plain.split_at(usize::from(negative));
    let zeros = "0".repeat(w.saturating_sub(plain.len()));
    assert_eq!(format!("{x:0w$}"), format!("{sign}{zeros}{body}"), "{at}");
    assert_eq!(format!("{x:*<0w$}"), format!("{sign}{zeros}{body}"), "{at}");
    // A precision adds zeros beyond the digits and removes nothing.
    let d = digits as usize;
    let longer = if p > d {
        let point = if d == 0 { "." } else { "" };
        format!("{plain}{point}{}", "0".repeat(p - d))
    } else {
        plain.to_string()
    };
    assert_eq!(format!("{x:.p$}"), longer, "{at}");
    assert_eq!(format!("{x:>w$.p$}"), format!("{longer:>w$}"), "{at}");
}

/// Table lookup on pseudo-random tables of many lengths (powers of two and
/// their neighbours included). Points are distinct or, for `dups`, repeated;
/// they span the whole range or a narrow window; values are wide or within a
/// few steps, so that slopes rise and fall and ties occur. Every point, its
/// two neighbours, every midpoint and both sides outside are read in every
/// mode, against a linear scan for the last point not above the abscissa.
pub fn interp_chk<const F: u32, const G: u32, const D: u32, const D2: u32>(seed: u64) {
    let mut r = Rng(seed | 1);
    for n in [1usize, 2, 3, 4, 5, 7, 8, 9, 16, 17, 31, 64, 300] {
        for variant in 0..6 {
            let (narrow, small_y, dups) =
                (variant & 1 == 1, (2..4).contains(&variant), variant >= 4);
            let mut px: Vec<i32> = (0..n)
                .map(|_| if narrow { r.i32() >> 20 } else { r.i32() })
                .collect();
            px.sort_unstable();
            if dups {
                // Repeat some points: a non-decreasing table.
                for k in 1..n {
                    if r.next().is_multiple_of(3) {
                        px[k] = px[k - 1];
                    }
                }
                px.sort_unstable();
            } else {
                px.dedup();
            }
            let n = px.len();
            let py: Vec<i32> = (0..n)
                .map(|_| {
                    if small_y {
                        (r.next() % 7) as i32 - 3
                    } else {
                        r.i32()
                    }
                })
                .collect();
            let fx: Vec<Fx32<F>> = px.iter().map(|&v| Fx32::from_raw(v)).collect();
            let fy: Vec<Fx32<G>> = py.iter().map(|&v| Fx32::from_raw(v)).collect();
            let dx: Vec<Dec32<D>> = px.iter().map(|&v| Dec32::from_raw(v)).collect();
            let dy: Vec<Dec32<D2>> = py.iter().map(|&v| Dec32::from_raw(v)).collect();
            let mut probes = vec![i32::MIN, i32::MAX, 0];
            for &p in &px {
                probes.extend([p.saturating_sub(1), p, p.saturating_add(1)]);
            }
            for w in px.windows(2) {
                probes.push(((w[0] as i64 + w[1] as i64) / 2) as i32);
                probes.push(((w[0] as i64 + w[1] as i64 + 1) / 2) as i32);
            }
            for &x in &probes {
                for m in MODES {
                    let want = if x < px[0] || x > px[n - 1] {
                        None
                    } else {
                        let i = px.iter().rposition(|&p| p <= x).unwrap();
                        if px[i] == x {
                            Some(py[i] as i128)
                        } else {
                            let den = px[i + 1] as i128 - px[i] as i128;
                            let num = py[i] as i128 * den
                                + (py[i + 1] as i128 - py[i] as i128) * (x as i128 - px[i] as i128);
                            Some(rnd(num, den, m))
                        }
                    };
                    let got = Fx32::<F>::from_raw(x).checked_interp(&fx, &fy, m);
                    assert_eq!(
                        got.map(|v| v.raw() as i128),
                        want,
                        "{px:?} {py:?} x={x} {m:?}"
                    );
                    let got = Dec32::<D>::from_raw(x).checked_interp(&dx, &dy, m);
                    assert_eq!(
                        got.map(|v| v.raw() as i128),
                        want,
                        "{px:?} {py:?} x={x} {m:?}"
                    );
                }
            }
            // Mismatched lengths and the empty table.
            assert_eq!(fx[0].checked_interp(&fx, &fy[..n - 1], Floor), None);
            assert_eq!(fx[0].checked_interp(&fx[..n - 1], &fy, Floor), None);
            assert_eq!(fx[0].checked_interp(&fx[..0], &fy[..0], Floor), None);
            assert_eq!(dx[0].checked_interp(&dx, &dy[..n - 1], Floor), None);
            assert_eq!(dx[0].checked_interp(&dx[..n - 1], &dy, Floor), None);
            assert_eq!(dx[0].checked_interp(&dx[..0], &dy[..0], Floor), None);
        }
    }
}

pub const BASES: [Base; 3] = [Base::Two, Base::E, Base::Ten];

/// The six results of one sine or cosine against each other: the directed
/// modes bracket the others, one step apart (the result is never a value
/// of the format but at zero).
pub fn trig_modes_chk(what: &str, raw: i32, call: impl Fn(Rounding) -> i32) {
    let (lo, hi) = (call(Floor), call(Ceil));
    if raw == 0 {
        assert_eq!(lo, hi, "{what}");
    } else {
        assert!(
            hi - lo == 1 || hi - lo == 2,
            "{what}: floor {lo}, ceil {hi}"
        );
    }
    for m in NEAREST.into_iter().chain([Trunc]) {
        let n = call(m);
        assert!(lo <= n && n <= hi, "{what} {m:?}: {n} outside [{lo}, {hi}]");
    }
}

/// The six results of one arctangent against each other: the directed
/// modes bracket the others, one step apart (two when a result is within
/// the allowance of a value). At the end of the range, where a directed
/// mode is `None`, only the contract is checked.
pub fn atan_modes_chk(what: &str, exact: bool, call: impl Fn(Rounding) -> Option<i32>) {
    let (Some(lo), Some(hi)) = (call(Floor), call(Ceil)) else {
        return;
    };
    if exact {
        assert_eq!((lo, hi), (0, 0), "{what}");
    } else {
        assert!(
            hi - lo == 1 || hi - lo == 2,
            "{what}: floor {lo}, ceil {hi}"
        );
    }
    for m in NEAREST.into_iter().chain([Trunc]) {
        let n = call(m);
        assert!(
            n.is_some_and(|n| lo <= n && n <= hi),
            "{what} {m:?}: {n:?} outside [{lo}, {hi}]"
        );
    }
}

/// Edge values of an `i64`: zero, both ends, the neighbours of powers of
/// two and of ten, and pseudo-random values.
pub fn grid64(seed: u64) -> Vec<i64> {
    let mut v: Vec<i128> = vec![0, i64::MIN as i128, i64::MAX as i128];
    for k in [0u32, 1, 2, 15, 30, 31, 32, 33, 47, 61, 62, 63] {
        for s in [-1i128, 1] {
            for o in [-1i128, 0, 1] {
                v.push(s * (1i128 << k) + o);
                v.push(s * 3 * (1i128 << k) / 2 + o);
            }
        }
    }
    for k in [1u32, 2, 9, 10, 17, 18] {
        for s in [-1i128, 1] {
            for o in [-1i128, 0, 1] {
                v.push(s * 10i128.pow(k) + o);
                v.push(s * 10i128.pow(k) / 2 + o);
            }
        }
    }
    let mut r = Rng(seed | 1);
    for _ in 0..24 {
        v.push(r.next() as i64 as i128);
        v.push((r.next() as i64 >> 31) as i128);
    }
    let mut out: Vec<i64> = v
        .into_iter()
        .filter(|x| fits64(*x))
        .map(|x| x as i64)
        .collect();
    out.sort();
    out.dedup();
    out
}

pub fn fits64(x: i128) -> bool {
    x >= i64::MIN as i128 && x <= i64::MAX as i128
}

pub fn fit64(x: i128) -> Option<i64> {
    fits64(x).then_some(x as i64)
}
