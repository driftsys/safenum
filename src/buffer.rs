//! Decimal text into a caller-supplied byte buffer, without `core::fmt`.
//!
//! `Display` goes through `core::fmt`, which costs code size on a small
//! target and cannot run in a `const` context. The functions here write the
//! same text with integer arithmetic only: `checked_text` on [`Dec32`],
//! [`Dec64`] and [`FxDisplay`], and the constant `TEXT_LEN` of each, the
//! buffer length that always suffices.

use crate::{Dec32, Dec64, FxDisplay};

/// The two kernels: the decimal text of `-mag * 10^-digits` or
/// `mag * 10^-digits` at the start of `buf`, for a magnitude of 32 and of 64
/// bits. The 32-bit one keeps the divisions by ten on one machine word.
macro_rules! write_decimal {
    ($name:ident, $len:ident, $uint:ty) => {
        /// The number of decimal digits of `mag`, at least 1.
        pub(crate) const fn $len(mag: $uint) -> usize {
            let mut len: usize = 1;
            let mut power: $uint = 10;
            while mag >= power {
                len = len.saturating_add(1);
                power = match power.checked_mul(10) {
                    Some(next) => next,
                    // `power` is the largest power of ten of the type.
                    None => break,
                };
            }
            len
        }

        /// Write the sign, the integer part and, for `digits > 0`, a point
        /// and exactly `digits` fractional digits, at the start of `buf`;
        /// return the written part, or `None` if `buf` is too short. A zero
        /// has no sign.
        #[expect(
            clippy::arithmetic_side_effects,
            reason = "a remainder of a division by ten is below ten: b'0' plus it is at most b'9'; the divisor is not zero"
        )]
        pub(crate) const fn $name(
            buf: &mut [u8],
            negative: bool,
            mag: $uint,
            digits: u32,
        ) -> Option<&[u8]> {
            let negative = negative && mag != 0;
            // At least one digit before the point: `digits + 1` in all.
            let fraction = digits as usize;
            let mut len = $len(mag);
            if len <= fraction {
                len = fraction.saturating_add(1);
            }
            if digits > 0 {
                len = len.saturating_add(1);
            }
            if negative {
                len = len.saturating_add(1);
            }
            let Some((out, _)) = buf.split_at_mut_checked(len) else {
                return None;
            };
            // From the last byte to the first: the fractional digits, the
            // point, the integer digits, the sign.
            let mut rest: &mut [u8] = out;
            let mut mag = mag;
            let mut before_point = if digits > 0 { Some(fraction) } else { None };
            while let [head @ .., last] = rest {
                if negative && head.is_empty() {
                    *last = b'-';
                } else if let Some(0) = before_point {
                    *last = b'.';
                    before_point = None;
                } else {
                    *last = b'0' + (mag % 10) as u8;
                    mag /= 10;
                    before_point = match before_point {
                        Some(left) => Some(left.saturating_sub(1)),
                        None => None,
                    };
                }
                rest = head;
            }
            Some(out)
        }
    };
}

write_decimal!(write_decimal_32, decimal_len_32, u32);
write_decimal!(write_decimal_64, decimal_len_64, u64);

impl<const D: u32> Dec32<D> {
    /// The length of the longest text of this type, in bytes: a buffer of
    /// `TEXT_LEN` bytes always suffices for [`Self::checked_text`]. It is
    /// 11 for `D = 0` (`-2147483648`) and 12 otherwise, with the point.
    pub const TEXT_LEN: usize = {
        let () = Self::SCALE_OK;
        if D == 0 { 11 } else { 12 }
    };

    /// Write the exact decimal text of the value at the start of `buf` and
    /// return the written part: the bytes of the `Display` text, in ASCII.
    /// `None` if `buf` is too short for this value; the buffer is then
    /// untouched. A buffer of [`Self::TEXT_LEN`] bytes is never too short.
    ///
    /// It does not use `core::fmt` and runs in a `const` context.
    ///
    /// ```
    /// use safenum::Dec32;
    /// let mut buf = [0u8; Dec32::<2>::TEXT_LEN];
    /// assert_eq!(Dec32::<2>::from_raw(-1234).checked_text(&mut buf), Some(&b"-12.34"[..]));
    /// assert_eq!(Dec32::<2>::from_raw(5).checked_text(&mut buf), Some(&b"0.05"[..]));
    /// assert_eq!(Dec32::<2>::from_raw(5).checked_text(&mut [0u8; 3]), None);
    ///
    /// // In a constant: the text and its length, computed by the compiler.
    /// const LIMIT: ([u8; Dec32::<1>::TEXT_LEN], usize) = {
    ///     let mut buf = [0u8; Dec32::<1>::TEXT_LEN];
    ///     let len = match Dec32::<1>::from_raw(1305).checked_text(&mut buf) {
    ///         Some(text) => text.len(),
    ///         None => panic!(),
    ///     };
    ///     (buf, len)
    /// };
    /// assert_eq!(&LIMIT.0[..LIMIT.1], b"130.5");
    /// ```
    pub const fn checked_text(self, buf: &mut [u8]) -> Option<&[u8]> {
        let () = Self::SCALE_OK;
        let raw = self.raw();
        write_decimal_32(buf, raw < 0, raw.unsigned_abs(), D)
    }
}

impl<const D: u32> Dec64<D> {
    /// The length of the longest text of this type, in bytes: a buffer of
    /// `TEXT_LEN` bytes always suffices for [`Self::checked_text`]. It is
    /// 20 for `D = 0` (`-9223372036854775808`) and 21 otherwise, with the
    /// point.
    pub const TEXT_LEN: usize = {
        let () = Self::SCALE_OK;
        if D == 0 { 20 } else { 21 }
    };

    /// Write the exact decimal text of the value at the start of `buf` and
    /// return the written part, with the contract of
    /// [`Dec32::checked_text`]: the bytes of the `Display` text, or `None`
    /// if `buf` is too short for this value.
    ///
    /// ```
    /// use safenum::Dec64;
    /// let mut buf = [0u8; Dec64::<3>::TEXT_LEN];
    /// let x = Dec64::<3>::from_raw(-12_345_678_901_500);
    /// assert_eq!(x.checked_text(&mut buf), Some(&b"-12345678901.500"[..]));
    /// assert_eq!(Dec64::<3>::MIN.checked_text(&mut buf).map(<[u8]>::len), Some(21));
    /// ```
    pub const fn checked_text(self, buf: &mut [u8]) -> Option<&[u8]> {
        let () = Self::SCALE_OK;
        let raw = self.raw();
        write_decimal_64(buf, raw < 0, raw.unsigned_abs(), D)
    }
}

impl<const DIGITS: u32> FxDisplay<DIGITS> {
    /// The length of the longest text of this type, in bytes: a buffer of
    /// `TEXT_LEN` bytes always suffices for [`Self::checked_text`]. It is
    /// 11 for `DIGITS = 0` (`-2147483648`, the least `Fx32<0>`) and
    /// `12 + DIGITS` otherwise, with the point and the fractional digits.
    pub const TEXT_LEN: usize = {
        // Refuses `DIGITS > 9` at compile time.
        let _ = Self::SCALE;
        if DIGITS == 0 {
            11
        } else {
            (DIGITS as usize).saturating_add(12)
        }
    };

    /// Write the rounded decimal text at the start of `buf` and return the
    /// written part: the bytes of the `Display` text, in ASCII. `None` if
    /// `buf` is too short for this value; the buffer is then untouched. A
    /// buffer of [`Self::TEXT_LEN`] bytes is never too short.
    ///
    /// It does not use `core::fmt` and runs in a `const` context; the
    /// rounding was done by [`Fx32::display`](crate::Fx32::display), with
    /// its mode.
    ///
    /// ```
    /// use safenum::{Fx32, FxDisplay, Rounding};
    /// let third = Fx32::<16>::from_raw(21_845); // 0.33332824...
    /// let mut buf = [0u8; FxDisplay::<4>::TEXT_LEN];
    /// let shown = third.display::<4>(Rounding::Ceil);
    /// assert_eq!(shown.checked_text(&mut buf), Some(&b"0.3334"[..]));
    /// ```
    pub const fn checked_text(self, buf: &mut [u8]) -> Option<&[u8]> {
        let scaled = self.scaled();
        write_decimal_64(buf, scaled < 0, scaled.unsigned_abs(), DIGITS)
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use std::string::ToString;

    use super::*;
    use crate::{Fx32, Rounding};

    /// The first `size` bytes of `buf`.
    fn first(buf: &mut [u8], size: usize) -> &mut [u8] {
        buf.get_mut(..size).unwrap_or(&mut [])
    }

    #[test]
    fn decimal_len_counts_the_digits() {
        let cases: [(u32, usize); 9] = [
            (0, 1),
            (1, 1),
            (9, 1),
            (10, 2),
            (99, 2),
            (100, 3),
            (999_999_999, 9),
            (1_000_000_000, 10),
            (u32::MAX, 10),
        ];
        for (mag, len) in cases {
            assert_eq!(decimal_len_32(mag), len, "{mag}");
            assert_eq!(decimal_len_64(mag as u64), len, "{mag}");
        }
        assert_eq!(decimal_len_64(9_999_999_999_999_999_999), 19);
        assert_eq!(decimal_len_64(10_000_000_000_000_000_000), 20);
        assert_eq!(decimal_len_64(u64::MAX), 20);
    }

    /// One row per value and number of fractional digits: the text.
    #[test]
    fn kernel_writes_sign_point_and_digits() {
        let cases: [(bool, u32, u32, &str); 14] = [
            (false, 0, 0, "0"),
            (true, 0, 0, "0"),
            (false, 0, 2, "0.00"),
            (true, 0, 2, "0.00"),
            (false, 7, 0, "7"),
            (true, 7, 0, "-7"),
            (false, 5, 2, "0.05"),
            (true, 5, 2, "-0.05"),
            (false, 50, 2, "0.50"),
            (false, 1234, 2, "12.34"),
            (true, 1234, 3, "-1.234"),
            (false, 1234, 4, "0.1234"),
            (false, 1234, 9, "0.000001234"),
            (true, 2_147_483_648, 9, "-2.147483648"),
        ];
        for (negative, mag, digits, want) in cases {
            let mut buf = [b'#'; 24];
            let got = write_decimal_32(&mut buf, negative, mag, digits);
            assert_eq!(got, Some(want.as_bytes()), "{want}");
            let mut buf = [b'#'; 24];
            let got = write_decimal_64(&mut buf, negative, mag as u64, digits);
            assert_eq!(got, Some(want.as_bytes()), "{want}");
        }
        let mut buf = [b'#'; 24];
        let got = write_decimal_64(&mut buf, true, 1 << 63, 18);
        assert_eq!(got, Some(&b"-9.223372036854775808"[..]));
    }

    #[test]
    fn a_short_buffer_is_refused_and_left_alone() {
        // "-12.34" needs six bytes.
        let x = Dec32::<2>::from_raw(-1234);
        for size in 0..6 {
            let mut buf = [b'#'; 6];
            assert_eq!(x.checked_text(first(&mut buf, size)), None, "{size}");
            assert_eq!(buf, [b'#'; 6], "{size}");
        }
        let mut buf = [b'#'; 8];
        assert_eq!(x.checked_text(&mut buf), Some(&b"-12.34"[..]));
        // Nothing is written after the text.
        assert_eq!(&buf, b"-12.34##");
        let mut buf = [b'#'; 6];
        assert_eq!(x.checked_text(&mut buf), Some(&b"-12.34"[..]));
    }

    #[test]
    fn text_len_is_reached_and_never_passed() {
        let mut buf = [0u8; 32];
        assert_eq!(Dec32::<0>::TEXT_LEN, 11);
        assert_eq!(
            Dec32::<0>::MIN.checked_text(&mut buf),
            Some(&b"-2147483648"[..])
        );
        assert_eq!(Dec32::<1>::TEXT_LEN, 12);
        assert_eq!(
            Dec32::<1>::MIN.checked_text(&mut buf),
            Some(&b"-214748364.8"[..])
        );
        assert_eq!(Dec32::<9>::TEXT_LEN, 12);
        assert_eq!(
            Dec32::<9>::MIN.checked_text(&mut buf),
            Some(&b"-2.147483648"[..])
        );
        assert_eq!(
            Dec32::<9>::MAX.checked_text(&mut buf),
            Some(&b"2.147483647"[..])
        );

        assert_eq!(Dec64::<0>::TEXT_LEN, 20);
        assert_eq!(
            Dec64::<0>::MIN.checked_text(&mut buf),
            Some(&b"-9223372036854775808"[..])
        );
        assert_eq!(Dec64::<18>::TEXT_LEN, 21);
        assert_eq!(
            Dec64::<18>::MIN.checked_text(&mut buf),
            Some(&b"-9.223372036854775808"[..])
        );
        assert_eq!(Dec64::<18>::MIN.checked_text(first(&mut buf, 20)), None);

        assert_eq!(FxDisplay::<0>::TEXT_LEN, 11);
        let least = Fx32::<0>::MIN.display::<0>(Rounding::Floor);
        assert_eq!(least.checked_text(&mut buf), Some(&b"-2147483648"[..]));
        assert_eq!(FxDisplay::<1>::TEXT_LEN, 13);
        let least = Fx32::<0>::MIN.display::<1>(Rounding::Floor);
        assert_eq!(least.checked_text(&mut buf), Some(&b"-2147483648.0"[..]));
        assert_eq!(FxDisplay::<9>::TEXT_LEN, 21);
        let least = Fx32::<0>::MIN.display::<9>(Rounding::Floor);
        assert_eq!(
            least.checked_text(&mut buf),
            Some(&b"-2147483648.000000000"[..])
        );
        assert_eq!(least.checked_text(first(&mut buf, 20)), None);
    }

    #[test]
    fn the_bytes_are_the_display_text() {
        let mut buf = [0u8; 32];
        for raw in [0, 1, -1, 5, -5, 99, 100, -100, 12_345, i32::MAX, i32::MIN] {
            let x = Dec32::<2>::from_raw(raw);
            assert_eq!(x.checked_text(&mut buf), Some(x.to_string().as_bytes()));
            let x = Dec32::<0>::from_raw(raw);
            assert_eq!(x.checked_text(&mut buf), Some(x.to_string().as_bytes()));
            let x = Dec64::<4>::from_raw(raw as i64 * 1_000_003);
            assert_eq!(x.checked_text(&mut buf), Some(x.to_string().as_bytes()));
            for mode in [Rounding::Floor, Rounding::Ceil] {
                let shown = Fx32::<16>::from_raw(raw).display::<3>(mode);
                assert_eq!(
                    shown.checked_text(&mut buf),
                    Some(shown.to_string().as_bytes())
                );
            }
        }
        // A value that rounds to zero has no sign, as in `Display`.
        let shown = Fx32::<16>::from_raw(-1).display::<2>(Rounding::Ceil);
        assert_eq!(shown.checked_text(&mut buf), Some(&b"0.00"[..]));
    }

    /// The text of a constant, written by the compiler.
    #[test]
    fn runs_in_a_const_item() {
        const TEXT: ([u8; Dec64::<3>::TEXT_LEN], usize) = {
            let mut buf = [0u8; Dec64::<3>::TEXT_LEN];
            let len = match Dec64::<3>::from_raw(-1_500).checked_text(&mut buf) {
                Some(text) => text.len(),
                None => panic!(),
            };
            (buf, len)
        };
        assert_eq!(TEXT.0.get(..TEXT.1), Some(&b"-1.500"[..]));
    }
}
