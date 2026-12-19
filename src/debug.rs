//! `Debug`: the value as a reader of a failed assertion needs it.
//!
//! A decimal value is written exactly, with its format: `Dec32<2>(12.34)`.
//! A binary value is written as its raw integer with its format,
//! `Fx32<24>(raw 8388608)`: its decimal text would be a rounding, and
//! `Debug` has no rounding mode. The other types show their fields in the
//! same form, under a name that carries their format parameters.

use core::fmt;

use crate::{Dec32, Dec64, Fx32, Fx64, FxDisplay, FxDisplay64, convert::Reciprocal};

/// The name of a type with its format parameters, such as `Dec32<2>` or
/// `MovingAverage<24, 4>`: what `Debug` writes before the value. It is
/// built once per type, at compile time, in a buffer of fixed length.
#[derive(Clone, Copy)]
pub(crate) struct TypeName {
    bytes: [u8; Self::CAPACITY],
    len: usize,
}

impl TypeName {
    /// Enough for the longest name of the crate, `MovingAverage64` with a
    /// two-digit format and a twenty-digit length: 41 characters.
    const CAPACITY: usize = 48;

    /// `name<p0, p1, ...>`. A name too long for the buffer is cut.
    pub(crate) const fn new(name: &str, params: &[u64]) -> Self {
        let mut out = Self {
            bytes: [0; Self::CAPACITY],
            len: 0,
        };
        out = out.push_all(name.as_bytes()).push(b'<');
        let mut rest = params;
        let mut first = true;
        while let [param, tail @ ..] = rest {
            if !first {
                out = out.push_all(b", ");
            }
            out = out.push_number(*param);
            first = false;
            rest = tail;
        }
        out.push(b'>')
    }

    /// One more character, unless the buffer is full.
    #[expect(
        clippy::arithmetic_side_effects,
        reason = "len is below the capacity of the buffer on this branch"
    )]
    const fn push(mut self, byte: u8) -> Self {
        if let Some((_, [slot, ..])) = self.bytes.split_at_mut_checked(self.len) {
            *slot = byte;
            self.len += 1;
        }
        self
    }

    const fn push_all(mut self, mut bytes: &[u8]) -> Self {
        while let [byte, rest @ ..] = bytes {
            self = self.push(*byte);
            bytes = rest;
        }
        self
    }

    /// The decimal digits of `x`, the most significant first.
    #[expect(
        clippy::arithmetic_side_effects,
        reason = "x % 10 is a digit, below 10: added to b'0' it is at most b'9'"
    )]
    const fn push_number(mut self, x: u64) -> Self {
        if x >= 10 {
            self = self.push_number(x / 10);
        }
        self.push(b'0' + (x % 10) as u8)
    }

    /// The name as text. The buffer holds ASCII when the name given to
    /// [`Self::new`] is ASCII; a name cut inside a character of several
    /// bytes gives the empty string.
    pub(crate) const fn as_str(&self) -> &str {
        match core::str::from_utf8(self.as_bytes()) {
            Ok(name) => name,
            Err(_) => "",
        }
    }

    /// The characters written so far.
    pub(crate) const fn as_bytes(&self) -> &[u8] {
        match self.bytes.split_at_checked(self.len) {
            Some((name, _)) => name,
            // Not reached: `push` never moves `len` past the buffer. No
            // test runs this line (checks/coverage/uncovered.txt).
            None => &[],
        }
    }

    /// Write `Name<..>(value)` as a derived `Debug` writes a tuple struct.
    pub(crate) fn debug_tuple(
        &self,
        f: &mut fmt::Formatter<'_>,
        value: &dyn fmt::Debug,
    ) -> fmt::Result {
        f.debug_tuple(self.as_str()).field(value).finish()
    }
}

/// A value written by its `Display` where a `Debug` is asked: the exact
/// decimal text, inside the parentheses that `Debug` draws.
struct Exact<'a, T>(&'a T);

impl<T: fmt::Display> fmt::Debug for Exact<'_, T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self.0, f)
    }
}

/// A raw integer, marked as such: `raw 8388608`. The flags go to the
/// integer, as they go to the field of a derived `Debug`.
struct Raw<T>(T);

impl<T: fmt::Debug> fmt::Debug for Raw<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("raw ")?;
        fmt::Debug::fmt(&self.0, f)
    }
}

/// A 128-bit integer of the state of a 64-bit filter, in decimal. The
/// formatting of `i128` in `core` carries a panic path on a 32-bit target
/// (`just no-panic`), so the digits are written as two 64-bit integers,
/// split by the reciprocal division of the crate. The flags are ignored.
pub(crate) struct Wide(pub(crate) i128);

impl Wide {
    /// `10^19`, the largest power of ten of a `u64`.
    const CHUNK: Reciprocal = Reciprocal::exact(10_000_000_000_000_000_000);
}

impl fmt::Debug for Wide {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // The magnitude is at most 2^127, so the high part is at most
        // 2^127 / 10^19, below 2^64.
        let (high, low) = Self::CHUNK.div_rem_wide(self.0.unsigned_abs());
        #[expect(
            clippy::cast_possible_truncation,
            reason = "the quotient is at most 2^127 / 10^19 < 2^64"
        )]
        let high = high as u64;
        let sign = if self.0 < 0 { "-" } else { "" };
        if high == 0 {
            write!(f, "{sign}{low}")
        } else {
            write!(f, "{sign}{high}{low:019}")
        }
    }
}

/// The type with its number of digits and the exact value: `Dec32<2>(12.34)`.
///
/// The form is that of a tuple struct, so `{:#?}` spreads it over three
/// lines and the flags reach the value as they reach a field. Up to 0.2
/// the derived form was `Dec32(1234)`, the raw integer without its scale.
///
/// ```
/// use safenum::Dec32;
/// let x = Dec32::<2>::from_raw(-1234);
/// assert_eq!(format!("{x:?}"), "Dec32<2>(-12.34)");
/// assert_eq!(format!("{x:#?}"), "Dec32<2>(\n    -12.34,\n)");
/// assert_eq!(format!("{:?}", Some(x)), "Some(Dec32<2>(-12.34))");
/// ```
impl<const D: u32> fmt::Debug for Dec32<D> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        const { TypeName::new("Dec32", &[D as u64]) }.debug_tuple(f, &Exact(self))
    }
}

/// The type with its number of fractional bits and the raw integer:
/// `Fx32<24>(raw 8388608)`, in the form of a tuple struct.
///
/// The raw integer is exact. The decimal text of a binary value is a
/// rounding, which takes a mode: [`Fx32::display`] writes it.
///
/// ```
/// use safenum::Fx32;
/// let half = Fx32::<24>::from_raw(1 << 23);
/// assert_eq!(format!("{half:?}"), "Fx32<24>(raw 8388608)");
/// assert_eq!(format!("{half:#?}"), "Fx32<24>(\n    raw 8388608,\n)");
/// assert_eq!(format!("{half:x?}"), "Fx32<24>(raw 800000)");
/// ```
impl<const F: u32> fmt::Debug for Fx32<F> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        const { TypeName::new("Fx32", &[F as u64]) }.debug_tuple(f, &Raw(self.raw()))
    }
}

/// The type with its number of digits and the rounded value, which its
/// decimal text holds exactly: `FxDisplay<4>(0.3333)`.
impl<const DIGITS: u32> fmt::Debug for FxDisplay<DIGITS> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        const { TypeName::new("FxDisplay", &[DIGITS as u64]) }.debug_tuple(f, &Exact(self))
    }
}

/// The type with its number of digits and the exact value:
/// `Dec64<4>(12.3400)`, in the form of [`Dec32`].
///
/// ```
/// use safenum::Dec64;
/// let x = Dec64::<4>::from_raw(-123_400);
/// assert_eq!(format!("{x:?}"), "Dec64<4>(-12.3400)");
/// assert_eq!(format!("{x:#?}"), "Dec64<4>(\n    -12.3400,\n)");
/// ```
impl<const D: u32> fmt::Debug for Dec64<D> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        const { TypeName::new("Dec64", &[D as u64]) }.debug_tuple(f, &Exact(self))
    }
}

/// The type with its number of fractional bits and the raw integer:
/// `Fx64<32>(raw 4294967296)`, in the form of [`Fx32`]. The decimal text
/// is a rounding, which takes a mode: [`Fx64::display`] writes it.
///
/// ```
/// use safenum::Fx64;
/// let one = Fx64::<32>::from_raw(1 << 32);
/// assert_eq!(format!("{one:?}"), "Fx64<32>(raw 4294967296)");
/// assert_eq!(format!("{one:x?}"), "Fx64<32>(raw 100000000)");
/// ```
impl<const F: u32> fmt::Debug for Fx64<F> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        const { TypeName::new("Fx64", &[F as u64]) }.debug_tuple(f, &Raw(self.raw()))
    }
}

/// The type with its number of digits and the rounded value, which its
/// decimal text holds exactly: `FxDisplay64<4>(0.3333)`.
impl<const DIGITS: u32> fmt::Debug for FxDisplay64<DIGITS> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        const { TypeName::new("FxDisplay64", &[DIGITS as u64]) }.debug_tuple(f, &Exact(self))
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use std::format;
    use std::string::String;

    use super::*;
    use crate::{Linear, Linear64, Rounding, Signal, SignalDef, SignalDef64};

    #[test]
    fn type_name_is_the_name_and_its_parameters() {
        assert_eq!(TypeName::new("Dec32", &[2]).as_str(), "Dec32<2>");
        assert_eq!(TypeName::new("Dec32", &[0]).as_str(), "Dec32<0>");
        assert_eq!(TypeName::new("Fx32", &[30]).as_str(), "Fx32<30>");
        assert_eq!(TypeName::new("Fx32", &[9]).as_str(), "Fx32<9>");
        assert_eq!(TypeName::new("Fx32", &[10]).as_str(), "Fx32<10>");
        assert_eq!(
            TypeName::new("T", &[1_234_567_890]).as_str(),
            "T<1234567890>"
        );
        assert_eq!(
            TypeName::new("T", &[100, 99, 101]).as_str(),
            "T<100, 99, 101>"
        );
        assert_eq!(
            TypeName::new("MovingAverage", &[24, 4]).as_str(),
            "MovingAverage<24, 4>"
        );
        assert_eq!(TypeName::new("T", &[]).as_str(), "T<>");
        assert_eq!(TypeName::new("", &[7]).as_str(), "<7>");
        // The longest name of the crate fits.
        let longest = TypeName::new("MovingAverage", &[30, u64::MAX]);
        assert_eq!(longest.as_str(), "MovingAverage<30, 18446744073709551615>");
        assert_eq!(longest.as_str().len(), 39);
        // A name too long is cut at the capacity, without a panic.
        let long = "x".repeat(60);
        assert_eq!(TypeName::new(&long, &[5]).as_str(), "x".repeat(48));
        let exact = "y".repeat(46);
        assert_eq!(TypeName::new(&exact, &[]).as_str(), format!("{exact}<>"));
        let one_over = "z".repeat(47);
        assert_eq!(
            TypeName::new(&one_over, &[]).as_str(),
            format!("{one_over}<")
        );
        // Cut inside a character of two bytes: no text rather than a wrong one.
        let accents = "\u{e9}".repeat(24);
        assert_eq!(TypeName::new(&accents, &[]).as_str(), accents);
        let odd = format!("a{}", "\u{e9}".repeat(24));
        assert_eq!(TypeName::new(&odd, &[]).as_str(), "");
    }

    #[test]
    fn debug_of_a_decimal_is_the_type_and_the_exact_value() {
        assert_eq!(
            format!("{:?}", Dec32::<2>::from_raw(1234)),
            "Dec32<2>(12.34)"
        );
        assert_eq!(format!("{:?}", Dec32::<2>::from_raw(-5)), "Dec32<2>(-0.05)");
        assert_eq!(format!("{:?}", Dec32::<2>::ZERO), "Dec32<2>(0.00)");
        assert_eq!(format!("{:?}", Dec32::<0>::from_raw(-7)), "Dec32<0>(-7)");
        assert_eq!(format!("{:?}", Dec32::<9>::MIN), "Dec32<9>(-2.147483648)");
        assert_eq!(format!("{:?}", Dec32::<9>::MAX), "Dec32<9>(2.147483647)");
        assert_eq!(
            format!("{:?}", Dec32::<3>::from_raw(1_050)),
            "Dec32<3>(1.050)"
        );
        // The pretty form of a tuple struct.
        assert_eq!(
            format!("{:#?}", Dec32::<2>::from_raw(1234)),
            "Dec32<2>(\n    12.34,\n)"
        );
        // Inside other values.
        assert_eq!(
            format!("{:?}", Some(Dec32::<1>::from_raw(5))),
            "Some(Dec32<1>(0.5))"
        );
        assert_eq!(
            format!("{:?}", [Dec32::<1>::from_raw(5), Dec32::from_raw(-15)]),
            "[Dec32<1>(0.5), Dec32<1>(-1.5)]"
        );
        assert_eq!(
            format!("{:#?}", Some(Dec32::<1>::from_raw(5))),
            "Some(\n    Dec32<1>(\n        0.5,\n    ),\n)"
        );
    }

    #[test]
    fn debug_of_a_binary_value_is_the_type_and_the_raw_integer() {
        assert_eq!(
            format!("{:?}", Fx32::<24>::from_raw(1 << 23)),
            "Fx32<24>(raw 8388608)"
        );
        assert_eq!(
            format!("{:?}", Fx32::<24>::from_raw(-1)),
            "Fx32<24>(raw -1)"
        );
        assert_eq!(format!("{:?}", Fx32::<0>::ZERO), "Fx32<0>(raw 0)");
        assert_eq!(
            format!("{:?}", Fx32::<30>::MIN),
            "Fx32<30>(raw -2147483648)"
        );
        assert_eq!(format!("{:?}", Fx32::<16>::MAX), "Fx32<16>(raw 2147483647)");
        assert_eq!(
            format!("{:#?}", Fx32::<24>::from_raw(1 << 23)),
            "Fx32<24>(\n    raw 8388608,\n)"
        );
        // The flags go to the integer, as for the field of a tuple struct.
        assert_eq!(
            format!("{:x?}", Fx32::<24>::from_raw(1 << 23)),
            "Fx32<24>(raw 800000)"
        );
        assert_eq!(
            format!("{:X?}", Fx32::<8>::from_raw(255)),
            "Fx32<8>(raw FF)"
        );
        assert_eq!(
            format!("{:#x?}", Fx32::<8>::from_raw(255)),
            "Fx32<8>(\n    raw 0xff,\n)"
        );
        assert_eq!(
            format!("{:6?}", Fx32::<8>::from_raw(-25)),
            "Fx32<8>(raw    -25)"
        );
        assert_eq!(
            format!("{:+?}", Fx32::<8>::from_raw(25)),
            "Fx32<8>(raw +25)"
        );
        assert_eq!(
            format!("{:06?}", Fx32::<8>::from_raw(-25)),
            "Fx32<8>(raw -00025)"
        );
    }

    /// The flags reach the value as they reach the field of a tuple struct:
    /// the text inside the parentheses is the `Display` with the same flags.
    #[test]
    fn debug_passes_the_flags_to_the_value() {
        let x = Dec32::<2>::from_raw(-1234);
        assert_eq!(format!("{x:9?}"), format!("Dec32<2>({x:9})"));
        assert_eq!(format!("{x:<9?}"), format!("Dec32<2>({x:<9})"));
        assert_eq!(format!("{x:+?}"), format!("Dec32<2>({x:+})"));
        assert_eq!(format!("{x:09?}"), format!("Dec32<2>({x:09})"));
        assert_eq!(format!("{x:.4?}"), format!("Dec32<2>({x:.4})"));
        let shown = Fx32::<16>::from_raw(-21_845).display::<4>(Rounding::Floor);
        assert_eq!(format!("{shown:?}"), "FxDisplay<4>(-0.3334)");
        assert_eq!(format!("{shown:#?}"), "FxDisplay<4>(\n    -0.3334,\n)");
        assert_eq!(format!("{shown:9?}"), format!("FxDisplay<4>({shown:9})"));
        let whole = Fx32::<1>::from_raw(3).display::<0>(Rounding::Ceil);
        assert_eq!(format!("{whole:?}"), "FxDisplay<0>(2)");
    }

    /// The types built on the numbers show their fields in the same form.
    #[test]
    fn debug_of_a_signal_shows_its_values() {
        let coding = match Linear::<2>::new(Dec32::from_raw(75), Dec32::from_raw(-4800)) {
            Some(coding) => coding,
            None => unreachable!("the factor is not zero"),
        };
        assert_eq!(
            format!("{coding:?}"),
            "Linear { factor: Dec32<2>(0.75), offset: Dec32<2>(-48.00) }"
        );
        let def = SignalDef {
            coding,
            raw_min: 0,
            raw_max: 250,
            not_available: Some(255),
            error: None,
        };
        assert_eq!(
            format!("{def:?}"),
            "SignalDef { coding: Linear { factor: Dec32<2>(0.75), offset: Dec32<2>(-48.00) }, \
             raw_min: 0, raw_max: 250, not_available: Some(255), error: None }"
        );
        assert_eq!(format!("{:?}", def.decode(184)), "Valid(Dec32<2>(90.00))");
        assert_eq!(format!("{:?}", def.decode(255)), "NotAvailable");
        assert_eq!(format!("{:?}", Signal::<Dec32<2>>::Error), "Error");
        assert_eq!(format!("{:?}", def.decode(251)), "OutOfRange");
        let pretty: String = format!("{:#?}", def.decode(184));
        assert_eq!(pretty, "Valid(\n    Dec32<2>(\n        90.00,\n    ),\n)");
    }

    #[test]
    fn debug_of_the_wide_types_is_that_of_the_narrow_ones() {
        assert_eq!(
            format!("{:?}", Dec64::<4>::from_raw(123_400)),
            "Dec64<4>(12.3400)"
        );
        assert_eq!(format!("{:?}", Dec64::<2>::from_raw(-5)), "Dec64<2>(-0.05)");
        assert_eq!(format!("{:?}", Dec64::<0>::from_raw(-7)), "Dec64<0>(-7)");
        assert_eq!(
            format!("{:?}", Dec64::<18>::MIN),
            "Dec64<18>(-9.223372036854775808)"
        );
        assert_eq!(
            format!("{:?}", Dec64::<18>::MAX),
            "Dec64<18>(9.223372036854775807)"
        );
        assert_eq!(
            format!("{:#?}", Dec64::<4>::from_raw(123_400)),
            "Dec64<4>(\n    12.3400,\n)"
        );
        assert_eq!(
            format!("{:?}", Some(Dec64::<1>::from_raw(5))),
            "Some(Dec64<1>(0.5))"
        );
        // The flags reach the value as they reach its `Display`.
        let x = Dec64::<2>::from_raw(-1234);
        assert_eq!(format!("{x:9?}"), format!("Dec64<2>({x:9})"));
        assert_eq!(format!("{x:<9?}"), format!("Dec64<2>({x:<9})"));
        assert_eq!(format!("{x:+?}"), format!("Dec64<2>({x:+})"));
        assert_eq!(format!("{x:09?}"), format!("Dec64<2>({x:09})"));
        assert_eq!(format!("{x:.4?}"), format!("Dec64<2>({x:.4})"));

        assert_eq!(
            format!("{:?}", Fx64::<32>::from_raw(1 << 32)),
            "Fx64<32>(raw 4294967296)"
        );
        assert_eq!(format!("{:?}", Fx64::<0>::ZERO), "Fx64<0>(raw 0)");
        assert_eq!(
            format!("{:?}", Fx64::<62>::MIN),
            "Fx64<62>(raw -9223372036854775808)"
        );
        assert_eq!(
            format!("{:?}", Fx64::<16>::MAX),
            "Fx64<16>(raw 9223372036854775807)"
        );
        assert_eq!(
            format!("{:#?}", Fx64::<32>::from_raw(-1)),
            "Fx64<32>(\n    raw -1,\n)"
        );
        assert_eq!(
            format!("{:x?}", Fx64::<32>::from_raw(1 << 32)),
            "Fx64<32>(raw 100000000)"
        );
        assert_eq!(
            format!("{:#x?}", Fx64::<8>::from_raw(255)),
            "Fx64<8>(\n    raw 0xff,\n)"
        );
        assert_eq!(
            format!("{:6?}", Fx64::<8>::from_raw(-25)),
            "Fx64<8>(raw    -25)"
        );
        assert_eq!(
            format!("{:+?}", Fx64::<8>::from_raw(25)),
            "Fx64<8>(raw +25)"
        );

        let shown = Fx64::<32>::from_raw(-1_431_655_766).display::<4>(Rounding::Floor);
        assert_eq!(format!("{shown:?}"), "FxDisplay64<4>(-0.3334)");
        assert_eq!(format!("{shown:#?}"), "FxDisplay64<4>(\n    -0.3334,\n)");
        let whole = Fx64::<1>::from_raw(3).display::<0>(Rounding::Ceil);
        assert_eq!(format!("{whole:?}"), "FxDisplay64<0>(2)");
    }

    /// The 128-bit state of a filter, against the formatting of `i128`.
    #[test]
    fn a_wide_integer_is_written_in_decimal() {
        const P19: i128 = 10_000_000_000_000_000_000;
        let cases = [
            0,
            1,
            -1,
            P19 - 1,
            P19,
            -P19,
            P19 + 7,
            2 * P19 - 1,
            1 << 64,
            -(1 << 125),
            i128::MAX,
            i128::MIN,
            i128::MIN + 1,
            123_456_789_000_000_000_000_000_000_042,
        ];
        for x in cases {
            assert_eq!(format!("{:?}", Wide(x)), format!("{x}"));
            assert_eq!(format!("{:#?}", Wide(x)), format!("{x}"));
            assert_eq!(format!("{:9x?}", Wide(x)), format!("{x}"));
        }
        assert_eq!(format!("{:?}", Wide(P19 + 7)), "10000000000000000007");
    }

    #[test]
    fn debug_of_a_wide_signal_shows_its_values() {
        let coding = match Linear64::<2>::new(Dec64::from_raw(75), Dec64::from_raw(-4800)) {
            Some(coding) => coding,
            None => unreachable!("the factor is not zero"),
        };
        assert_eq!(
            format!("{coding:?}"),
            "Linear64 { factor: Dec64<2>(0.75), offset: Dec64<2>(-48.00) }"
        );
        let def = SignalDef64 {
            coding,
            raw_min: 0,
            raw_max: 250,
            not_available: Some(255),
            error: None,
        };
        assert_eq!(
            format!("{def:?}"),
            "SignalDef64 { coding: Linear64 { factor: Dec64<2>(0.75), offset: Dec64<2>(-48.00) }, \
             raw_min: 0, raw_max: 250, not_available: Some(255), error: None }"
        );
        assert_eq!(format!("{:?}", def.decode(184)), "Valid(Dec64<2>(90.00))");
        assert_eq!(format!("{:?}", def.decode(255)), "NotAvailable");
    }
}
