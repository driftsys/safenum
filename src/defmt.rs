//! `defmt::Format`, behind the `defmt` feature.
//!
//! On a microcontroller the logs go through `defmt`, which sends the
//! arguments of a message and leaves the formatting to the host. None of
//! the implementations here uses `core::fmt`.
//!
//! - A decimal value logs its exact text, written into a buffer on the
//!   stack by `checked_text`: `12.34`.
//! - A binary value logs its raw integer with its format, as its `Debug`
//!   does: `Fx32<24>(raw 8388608)`. Its decimal text would be a rounding,
//!   and a rounding takes a mode; [`FxDisplay`] is that text, and logs it.
//! - [`Signal`], [`Rounding`] and [`ParseDecError`] log the name of their
//!   variant, and a valid signal its value: `Valid(12.34)`.

use ::defmt::{Format, Formatter, write};

use crate::{Dec32, Dec64, Fx32, Fx64, FxDisplay, ParseDecError, Rounding, Signal};

/// The text `checked_text` wrote, as a `str`. The bytes are ASCII digits,
/// a point and a sign, and the buffers below are as long as the longest
/// text of their type: both fallbacks are unreachable, and are a `?` so
/// that a defect would show in the log and not stop the program.
pub(crate) fn text(written: Option<&[u8]>) -> &str {
    match written {
        Some(bytes) => match core::str::from_utf8(bytes) {
            Ok(text) => text,
            Err(_) => "?",
        },
        None => "?",
    }
}

/// The exact decimal text, as `Display` writes it: `-12.34`.
impl<const D: u32> Format for Dec32<D> {
    fn format(&self, f: Formatter<'_>) {
        // `Dec32::<D>::TEXT_LEN` is 12 at most.
        let mut buf = [0u8; 12];
        write!(f, "{=str}", text(self.checked_text(&mut buf)));
    }
}

/// The exact decimal text, as `Display` writes it.
impl<const D: u32> Format for Dec64<D> {
    fn format(&self, f: Formatter<'_>) {
        // `Dec64::<D>::TEXT_LEN` is 21 at most.
        let mut buf = [0u8; 21];
        write!(f, "{=str}", text(self.checked_text(&mut buf)));
    }
}

/// The raw integer with the format: `Fx32<24>(raw 8388608)`. The host
/// receives the two integers; nothing is rounded.
impl<const F: u32> Format for Fx32<F> {
    fn format(&self, f: Formatter<'_>) {
        write!(f, "Fx32<{=u32}>(raw {=i32})", F, self.raw());
    }
}

/// The raw integer with the format: `Fx64<32>(raw 6442450944)`.
impl<const F: u32> Format for Fx64<F> {
    fn format(&self, f: Formatter<'_>) {
        write!(f, "Fx64<{=u32}>(raw {=i64})", F, self.raw());
    }
}

/// The rounded decimal text, as `Display` writes it: the way to log a
/// binary value in decimal, with the digits and the mode of
/// [`Fx32::display`].
impl<const DIGITS: u32> Format for FxDisplay<DIGITS> {
    fn format(&self, f: Formatter<'_>) {
        // `FxDisplay::<DIGITS>::TEXT_LEN` is 21 at most.
        let mut buf = [0u8; 21];
        write!(f, "{=str}", text(self.checked_text(&mut buf)));
    }
}

/// The name of the mode: `NearestTiesEven`.
impl Format for Rounding {
    fn format(&self, f: Formatter<'_>) {
        match self {
            Self::Floor => write!(f, "Floor"),
            Self::Ceil => write!(f, "Ceil"),
            Self::Trunc => write!(f, "Trunc"),
            Self::NearestTiesAway => write!(f, "NearestTiesAway"),
            Self::NearestTiesEven => write!(f, "NearestTiesEven"),
            Self::NearestTiesUp => write!(f, "NearestTiesUp"),
        }
    }
}

/// The name of the reason: `TooManyDigits`.
impl Format for ParseDecError {
    fn format(&self, f: Formatter<'_>) {
        match self {
            Self::Invalid => write!(f, "Invalid"),
            Self::TooManyDigits => write!(f, "TooManyDigits"),
            Self::OutOfRange => write!(f, "OutOfRange"),
        }
    }
}

/// `Valid(value)` with the value as it logs itself, or the name of the
/// reason there is none: `NotAvailable`, `Error`, `OutOfRange`.
impl<T: Format> Format for Signal<T> {
    fn format(&self, f: Formatter<'_>) {
        match self {
            Self::Valid(value) => write!(f, "Valid({})", value),
            Self::NotAvailable => write!(f, "NotAvailable"),
            Self::Error => write!(f, "Error"),
            Self::OutOfRange => write!(f, "OutOfRange"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::text;
    use crate::{Dec32, Dec64, Fx32, Rounding};

    #[test]
    fn text_is_what_was_written() {
        let mut buf = [0u8; 12];
        assert_eq!(
            text(Dec32::<2>::from_raw(-1234).checked_text(&mut buf)),
            "-12.34"
        );
        assert_eq!(text(Dec32::<9>::MIN.checked_text(&mut buf)), "-2.147483648");
        let mut buf = [0u8; 21];
        assert_eq!(
            text(Dec64::<18>::MIN.checked_text(&mut buf)),
            "-9.223372036854775808"
        );
        let shown = Fx32::<0>::MIN.display::<9>(Rounding::Floor);
        assert_eq!(text(shown.checked_text(&mut buf)), "-2147483648.000000000");
        assert_eq!(text(Some(b"0")), "0");
    }

    #[test]
    fn text_marks_what_cannot_be_logged() {
        // A buffer too short, and bytes that are not a text: neither occurs
        // in a `Format` implementation, and neither stops the program.
        let mut buf = [0u8; 3];
        assert_eq!(
            text(Dec32::<2>::from_raw(-1234).checked_text(&mut buf)),
            "?"
        );
        assert_eq!(text(None), "?");
        assert_eq!(text(Some(&[0xFF, b'1'])), "?");
    }
}
