//! Exact i128 specification of rounded division, written independently of
//! the implementation: it checks a candidate quotient against the definition
//! of each mode instead of recomputing it.

// Each test binary uses its own part of these helpers.
#![allow(dead_code)]

pub mod big;
pub mod faithful;
#[cfg(feature = "float")]
pub mod float;
pub mod strategy;
pub mod wide;

use safenum::{ParseDecError, Rounding};

/// Is `q` the correct rounding of the exact rational `n / d` under `mode`?
pub fn is_rounded_quotient(n: i128, d: i128, mode: Rounding, q: i128) -> bool {
    assert!(d != 0);
    let (n, d) = if d < 0 { (-n, -d) } else { (n, d) };
    match mode {
        Rounding::Floor => q * d <= n && n < (q + 1) * d,
        Rounding::Ceil => (q - 1) * d < n && n <= q * d,
        Rounding::Trunc => {
            let (an, aq) = (n.abs(), q.abs());
            aq * d <= an && an < (aq + 1) * d && (q == 0 || (q < 0) == (n < 0))
        }
        Rounding::NearestTiesAway | Rounding::NearestTiesEven | Rounding::NearestTiesUp => {
            let twice_err = (2 * n - 2 * q * d).abs();
            if twice_err < d {
                true
            } else if twice_err == d {
                match mode {
                    // Away from zero: the candidate is the larger magnitude.
                    Rounding::NearestTiesAway => (q * d).abs() > n.abs(),
                    // Towards +infinity: the candidate is the upper one.
                    Rounding::NearestTiesUp => q * d > n,
                    _ => q % 2 == 0,
                }
            } else {
                false
            }
        }
    }
}

/// Is `r` the correct rounding of the real square root of `n` under `mode`?
/// Checked from the definition, by squaring. A root is never on a midpoint,
/// so the nearest modes share one condition.
pub fn is_rounded_sqrt(n: u128, mode: Rounding, r: u128) -> bool {
    match mode {
        Rounding::Floor | Rounding::Trunc => r * r <= n && n < (r + 1) * (r + 1),
        Rounding::Ceil => n <= r * r && (r == 0 || (r - 1) * (r - 1) < n),
        _ => {
            // (r - 1/2)^2 < n < (r + 1/2)^2, multiplied by 4.
            4 * n < (2 * r + 1) * (2 * r + 1) && (r == 0 || (2 * r - 1) * (2 * r - 1) < 4 * n)
        }
    }
}

pub const MODES: [Rounding; 6] = [
    Rounding::Floor,
    Rounding::Ceil,
    Rounding::Trunc,
    Rounding::NearestTiesAway,
    Rounding::NearestTiesEven,
    Rounding::NearestTiesUp,
];

/// `Some(x)` when `x` is an `i32`, as the `checked_` operations return it.
pub fn fit(x: i128) -> Option<i128> {
    (x == sat(x)).then_some(x)
}

pub fn sat(x: i128) -> i128 {
    x.clamp(i32::MIN as i128, i32::MAX as i128)
}

/// The unique integer satisfying `is_rounded_quotient`, found from the floor.
pub fn exact_round(n: i128, d: i128, mode: Rounding) -> i128 {
    let f = n.div_euclid(d);
    for q in [f - 1, f, f + 1] {
        if is_rounded_quotient(n, d, mode, q) {
            return q;
        }
    }
    unreachable!("no rounded quotient near the floor")
}

/// An independent reading of decimal text with `d` digits, for the 32-bit
/// type.
pub fn parse_ref(text: &str, d: u32) -> Result<i128, ParseDecError> {
    fit(parse_wide_ref(text, d)?).ok_or(ParseDecError::OutOfRange)
}

/// The same reading for the 64-bit type.
pub fn parse_ref64(text: &str, d: u32) -> Result<i128, ParseDecError> {
    fit64(parse_wide_ref(text, d)?).ok_or(ParseDecError::OutOfRange)
}

/// The value of a decimal text with `d` digits, in i128, before any range
/// check. A text of more than 30 significant digits is out of every range.
fn parse_wide_ref(text: &str, d: u32) -> Result<i128, ParseDecError> {
    let (neg, body) = match text.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, text),
    };
    let (int, frac) = match body.split_once('.') {
        Some((i, f)) if !f.is_empty() => (i, f),
        Some(_) => return Err(ParseDecError::Invalid),
        None => (body, ""),
    };
    let digits = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
    if int.is_empty() || !digits(int) || !digits(frac) {
        return Err(ParseDecError::Invalid);
    }
    if frac.len() > d as usize {
        return Err(ParseDecError::TooManyDigits);
    }
    let mut all = String::from(int);
    all.push_str(frac);
    all.extend(std::iter::repeat_n('0', d as usize - frac.len()));
    // Long inputs are out of range whatever their digits; keep i128 safe.
    let trimmed = all.trim_start_matches('0');
    if trimmed.len() > 30 {
        return Err(ParseDecError::OutOfRange);
    }
    let mag: i128 = if trimmed.is_empty() {
        0
    } else {
        trimmed.parse().map_err(|_| ParseDecError::Invalid)?
    };
    Ok(if neg { -mag } else { mag })
}

/// The flags of a format specification that place a number in a field.
#[derive(Clone, Copy, Debug)]
pub struct Flags {
    pub fill: char,
    /// `<`, `^` or `>`, when one is written.
    pub align: Option<char>,
    pub plus: bool,
    pub zero: bool,
    pub width: usize,
    pub precision: Option<usize>,
}

/// An independent writing of the decimal `raw * 10^-d` with flags, by
/// operations on strings: the digits of the integer with a point `d` from
/// the end, the zeros a longer precision adds, then the sign, and the fill
/// or the zeros that bring the text to the width.
pub fn display_ref(raw: i128, d: u32, flags: Flags) -> String {
    let d = d as usize;
    let mut body = format!("{:0>1$}", raw.unsigned_abs(), d + 1);
    let shown = flags.precision.map_or(d, |p| p.max(d));
    if shown > 0 {
        body.insert(body.len() - d, '.');
        body.extend(std::iter::repeat_n('0', shown - d));
    }
    let sign = match (raw < 0, flags.plus) {
        (true, _) => "-",
        (false, true) => "+",
        (false, false) => "",
    };
    let missing = flags.width.saturating_sub(sign.len() + body.len());
    if flags.zero {
        return format!("{sign}{}{body}", "0".repeat(missing));
    }
    let fill = |n: usize| flags.fill.to_string().repeat(n);
    match flags.align {
        Some('<') => format!("{sign}{body}{}", fill(missing)),
        Some('^') => format!(
            "{}{sign}{body}{}",
            fill(missing / 2),
            fill(missing - missing / 2)
        ),
        _ => format!("{}{sign}{body}", fill(missing)),
    }
}

/// The text of `$x` under 64 format specifications, each with its flags:
/// eight fills and alignments, with and without `+`, `0` and a precision.
/// The width `$w` and the precision `$p` are given at run time.
#[macro_export]
macro_rules! flag_texts {
    ($x:expr, $w:expr, $p:expr) => {{
        let mut out: Vec<($crate::common::Flags, String)> = Vec::new();
        $crate::flag_row!(out, $x, $w, $p, "", ' ', None);
        $crate::flag_row!(out, $x, $w, $p, "<", ' ', Some('<'));
        $crate::flag_row!(out, $x, $w, $p, "^", ' ', Some('^'));
        $crate::flag_row!(out, $x, $w, $p, ">", ' ', Some('>'));
        $crate::flag_row!(out, $x, $w, $p, "*<", '*', Some('<'));
        $crate::flag_row!(out, $x, $w, $p, "*^", '*', Some('^'));
        $crate::flag_row!(out, $x, $w, $p, "0>", '0', Some('>'));
        $crate::flag_row!(out, $x, $w, $p, "-^", '-', Some('^'));
        out
    }};
}

/// One fill and alignment of `flag_texts`, with the four sign and zero
/// combinations.
#[macro_export]
macro_rules! flag_row {
    ($out:ident, $x:expr, $w:expr, $p:expr, $a:literal, $fill:expr, $align:expr) => {
        $crate::flag_cell!($out, $x, $w, $p, $a, $fill, $align, "", false, "", false);
        $crate::flag_cell!($out, $x, $w, $p, $a, $fill, $align, "+", true, "", false);
        $crate::flag_cell!($out, $x, $w, $p, $a, $fill, $align, "", false, "0", true);
        $crate::flag_cell!($out, $x, $w, $p, $a, $fill, $align, "+", true, "0", true);
    };
}

/// One specification of `flag_texts`, without and with the precision.
#[macro_export]
macro_rules! flag_cell {
    ($out:ident, $x:expr, $w:expr, $p:expr, $a:literal, $fill:expr, $align:expr,
     $s:literal, $plus:expr, $z:literal, $zero:expr) => {
        let flags = $crate::common::Flags {
            fill: $fill,
            align: $align,
            plus: $plus,
            zero: $zero,
            width: $w,
            precision: None,
        };
        $out.push((flags, format!(concat!("{:", $a, $s, $z, "1$}"), $x, $w)));
        let flags = $crate::common::Flags {
            precision: Some($p),
            ..flags
        };
        $out.push((
            flags,
            format!(concat!("{:", $a, $s, $z, "1$.2$}"), $x, $w, $p),
        ));
    };
}

/// The exact decimal text of `raw * 2^-f`, for `f <= 64`: the integer part,
/// then the `f` digits that a binary fraction of `f` bits has, one
/// multiplication by ten per digit.
pub fn binary_text(raw: i128, f: u32) -> String {
    let mag = raw.unsigned_abs();
    let mut text = format!("{}{}", if raw < 0 { "-" } else { "" }, mag >> f);
    let mask = (1u128 << f) - 1;
    let mut rem = mag & mask;
    if f > 0 {
        text.push('.');
    }
    for _ in 0..f {
        rem *= 10;
        text.push(char::from(b'0' + (rem >> f) as u8));
        rem &= mask;
    }
    text
}

/// The exact value of a decimal text rounded once to a multiple of `2^-f`,
/// with big integers and from the definition of each mode: the raw integer
/// before any range check, or `None` for an integer part of more than 25
/// digits, which is out of every range. `Err(Invalid)` for a text outside
/// the grammar `-?digits(.digits)?`.
pub fn fx_parse_ref(text: &str, f: u32, mode: Rounding) -> Result<Option<i128>, ParseDecError> {
    use big::Big;
    use std::cmp::Ordering;
    let (neg, body) = match text.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, text),
    };
    let (int, frac) = match body.split_once('.') {
        Some((i, f)) if !f.is_empty() => (i, f),
        Some(_) => return Err(ParseDecError::Invalid),
        None => (body, ""),
    };
    let digits = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
    if int.is_empty() || !digits(int) || !digits(frac) {
        return Err(ParseDecError::Invalid);
    }
    let int = int.trim_start_matches('0');
    if int.len() > 25 {
        return Ok(None);
    }
    // The text is num / den with den = 10^n; the result is num * 2^f / den.
    let mut num = Big::zero();
    for b in int.bytes().chain(frac.bytes()) {
        num = num.mul_u64(10).add(&Big::from_u64((b - b'0') as u64));
    }
    let num = num.shl(f);
    let (mut den, mut q) = (Big::from_u64(1), num.clone());
    for _ in 0..frac.len() {
        den = den.mul_u64(10);
        q = q.div_u64(10);
    }
    let rem = num.sub(&q.mul(&den));
    let half = rem.mul_u64(2).cmp(&den);
    let q = q.low_u128() as i128;
    let up = match mode {
        Rounding::Floor => neg && !rem.is_zero(),
        Rounding::Ceil => !neg && !rem.is_zero(),
        Rounding::Trunc => false,
        Rounding::NearestTiesAway => half != Ordering::Less,
        Rounding::NearestTiesEven => {
            half == Ordering::Greater || (half == Ordering::Equal && q % 2 == 1)
        }
        Rounding::NearestTiesUp => half == Ordering::Greater || (half == Ordering::Equal && !neg),
    };
    let mag = q + i128::from(up);
    Ok(Some(if neg { -mag } else { mag }))
}

/// `fx_parse_ref` with the range of the 32-bit type.
pub fn fx32_parse_ref(text: &str, f: u32, mode: Rounding) -> Result<i128, ParseDecError> {
    fx_parse_ref(text, f, mode)?
        .and_then(fit)
        .ok_or(ParseDecError::OutOfRange)
}

/// `fx_parse_ref` with the range of the 64-bit type.
pub fn fx64_parse_ref(text: &str, f: u32, mode: Rounding) -> Result<i128, ParseDecError> {
    fx_parse_ref(text, f, mode)?
        .and_then(fit64)
        .ok_or(ParseDecError::OutOfRange)
}

pub fn fit64(x: i128) -> Option<i128> {
    (x == sat64(x)).then_some(x)
}

pub fn sat64(x: i128) -> i128 {
    x.clamp(i64::MIN as i128, i64::MAX as i128)
}

/// Is `q` the correct rounding of `n / d` under `mode`, for `d > 0` and a
/// numerator of up to 126 bits? The definition of each mode is read on the
/// remainder `n - q d`, which is small, so that nothing overflows where
/// `is_rounded_quotient` would double the numerator.
pub fn is_rounded_quotient_wide(n: i128, d: i128, mode: Rounding, q: i128) -> bool {
    assert!(d > 0);
    let r = n - q * d;
    let mag = r.abs();
    match mode {
        Rounding::Floor => 0 <= r && r < d,
        Rounding::Ceil => -d < r && r <= 0,
        // Towards zero: the remainder has the sign of the numerator.
        Rounding::Trunc => mag < d && (r == 0 || (r < 0) == (n < 0)),
        Rounding::NearestTiesAway | Rounding::NearestTiesEven | Rounding::NearestTiesUp => {
            if mag >= d {
                return false;
            }
            match mag.cmp(&(d - mag)) {
                std::cmp::Ordering::Less => true,
                std::cmp::Ordering::Greater => false,
                std::cmp::Ordering::Equal => match mode {
                    // Away from zero: q d is beyond n, seen from zero.
                    Rounding::NearestTiesAway => (r < 0) != (n < 0),
                    // Towards +infinity: q d is above n.
                    Rounding::NearestTiesUp => r < 0,
                    _ => q % 2 == 0,
                },
            }
        }
    }
}

/// The unique integer satisfying `is_rounded_quotient_wide`.
pub fn exact_round_wide(n: i128, d: i128, mode: Rounding) -> i128 {
    let f = n.div_euclid(d);
    for q in [f, f + 1] {
        if is_rounded_quotient_wide(n, d, mode, q) {
            return q;
        }
    }
    unreachable!("no rounded quotient beside the floor")
}

/// The reference of the 64-bit interpolation: `y0 + (y1 - y0) * num / den`
/// rounded per `mode`, for `num <= den` and `den > 0`.
///
/// The value is formed as the weighted mean of the two ends, each moved up
/// by 2^63 so that every term is positive: `(y0' * (den - num) + y1' * num)
/// / den`, on a number of unbounded size. Its floor and its remainder give
/// the rounding, and the offset is taken back at the end. Nothing is shared
/// with the library, which adds a rounded step to `y0`.
pub fn interp_ref_wide(y0: i64, y1: i64, num: u64, den: u64, mode: Rounding) -> i128 {
    use big::Big;
    use std::cmp::Ordering;
    let up = |y: i64| Big::from_u64((y as i128 + (1 << 63)) as u64);
    let n = up(y0).mul_u64(den - num).add(&up(y1).mul_u64(num));
    let q = n.div_u64(den);
    let rem = n.sub(&q.mul_u64(den));
    // The floor of the true value, which the offset left even or odd as it
    // was.
    let floor = q.low_u128() as i128 - (1 << 63);
    if rem.is_zero() {
        return floor;
    }
    let twice = rem.mul_u64(2).cmp(&Big::from_u64(den));
    let negative = floor < 0;
    let round_up = match mode {
        Rounding::Floor => false,
        Rounding::Ceil => true,
        Rounding::Trunc => negative,
        _ => match twice {
            Ordering::Greater => true,
            Ordering::Less => false,
            Ordering::Equal => match mode {
                Rounding::NearestTiesAway => !negative,
                Rounding::NearestTiesEven => floor & 1 != 0,
                _ => true,
            },
        },
    };
    floor + round_up as i128
}

/// The decimal text of `raw * 10^-digits`, built digit by digit from the
/// last one: the sign, at least one integer digit and, for `digits > 0`, a
/// point and exactly `digits` digits. It uses no formatting machinery.
pub fn decimal_text_ref(raw: i128, digits: u32) -> String {
    let mut mag = raw.unsigned_abs();
    let mut out = Vec::new();
    for _ in 0..digits {
        out.push(b'0' + (mag % 10) as u8);
        mag /= 10;
    }
    if digits > 0 {
        out.push(b'.');
    }
    loop {
        out.push(b'0' + (mag % 10) as u8);
        mag /= 10;
        if mag == 0 {
            break;
        }
    }
    if raw < 0 {
        out.push(b'-');
    }
    out.reverse();
    String::from_utf8(out).unwrap()
}

/// The contract of a `checked_text`: `want` at the start of a buffer that
/// is long enough, with the bytes after it untouched; `None` and an
/// untouched buffer for every shorter length; and `want` no longer than
/// `max_len`, the `TEXT_LEN` of the type.
pub fn check_text(
    want: &str,
    max_len: usize,
    write: impl for<'a> Fn(&'a mut [u8]) -> Option<&'a [u8]>,
) {
    const MARK: u8 = 0xAA;
    let len = want.len();
    assert!(len <= max_len, "{want}: longer than TEXT_LEN = {max_len}");
    for size in [len, max_len, max_len + 2] {
        let mut buf = vec![MARK; size];
        assert_eq!(write(&mut buf), Some(want.as_bytes()), "{want} into {size}");
        assert_eq!(&buf[..len], want.as_bytes(), "{want} into {size}");
        assert!(buf[len..].iter().all(|&b| b == MARK), "{want} into {size}");
    }
    for size in 0..len {
        let mut buf = vec![MARK; size];
        assert_eq!(write(&mut buf), None, "{want} into {size}");
        assert!(buf.iter().all(|&b| b == MARK), "{want} into {size}");
    }
}
