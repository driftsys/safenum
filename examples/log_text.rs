//! Task: read values from a text log, compute on them, and write the
//! results back as text.
//!
//! Formats: `Dec32<2>` for what the log holds; `Fx32<16>` for a value
//! computed in binary.
//!
//! Error: none for the decimal values. Parsing never rounds: text with more
//! digits than the format holds is refused, and what `Display` writes reads
//! back to the same value (docs/reference/dec.md). A binary value has no
//! `Display`: printing it in decimal is a rounding, so it takes the number
//! of digits and a mode, and the error is at most half of the last digit
//! printed with a nearest mode (docs/reference/fx.md).
//!
//! Run with `cargo run --example log_text`.

use safenum::{Dec32, Fx32, ParseDecError, Rounding};

type Volts = Dec32<2>;

const MODE: Rounding = Rounding::NearestTiesEven;

/// The sum of the lines of a log, or the first error with its line number.
fn total(log: &str) -> Result<Volts, (usize, Option<ParseDecError>)> {
    let mut sum = Volts::ZERO;
    for (number, line) in log.lines().enumerate() {
        let value = Volts::parse(line).map_err(|error| (number, Some(error)))?;
        // An overflow of the sum is reported, with no parse error.
        sum = sum.checked_add(value).ok_or((number, None))?;
    }
    Ok(sum)
}

pub fn main() {
    // Fewer digits than the format are padded; the sum is exact.
    let sum = total("12.5\n-0.07\n3");
    assert_eq!(sum, Ok(Volts::from_raw(1543)));

    // Display writes every digit of the format, and parses back.
    let text = Volts::from_raw(1543).to_string();
    assert_eq!(text, "15.43");
    assert_eq!(Volts::parse(&text), Ok(Volts::from_raw(1543)));
    assert_eq!(Volts::from_raw(-7).to_string(), "-0.07");

    // A third digit is refused, not rounded away; so is anything malformed.
    assert_eq!(
        total("1.00\n1.005"),
        Err((1, Some(ParseDecError::TooManyDigits)))
    );
    assert_eq!(total("1.00\n 2.00"), Err((1, Some(ParseDecError::Invalid))));
    assert_eq!(
        total("99999999999"),
        Err((0, Some(ParseDecError::OutOfRange)))
    );

    // A binary value is printed to a chosen number of digits, with a mode.
    // 1/3 in Fx32<16> is 21845 / 65536 = 0.33332824...
    let third = Fx32::<16>::from_raw(21_845);
    assert_eq!(third.display::<4>(MODE).to_string(), "0.3333");
    assert_eq!(third.display::<4>(Rounding::Ceil).to_string(), "0.3334");
    // Sixteen fractional bits are exact with sixteen digits, not with nine:
    // the display is still a rounding.
    assert_eq!(third.display::<9>(MODE).to_string(), "0.333328247");

    println!("sum of the log: {text} V");
}
