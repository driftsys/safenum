//! Signals carried as raw integers: the linear coding `value = raw * factor
//! + offset`, and the validity of what was received.

use core::fmt::{self, Write as _};

use crate::{Dec32, Rounding, convert::div_round_pos};

/// A linear coding between a raw integer and a decimal value:
/// `value = raw * factor + offset`.
///
/// This is how a signal is described in a bus database: a factor and an
/// offset written in decimal. Both are held exactly, with `D` digits, so
/// decoding is exact: there is no rounding in [`Self::checked_decode`].
/// Encoding divides by the factor and takes a [`Rounding`] mode.
///
/// ```
/// use safenum::{Dec32, Linear, Rounding};
/// // An engine temperature: 0.75 degree per unit, from -48 degrees.
/// let coding = Linear::<2>::new(Dec32::from_raw(75), Dec32::from_raw(-4800)).unwrap();
/// let t = coding.checked_decode(184).unwrap();
/// assert_eq!(t.to_string(), "90.00");
/// assert_eq!(coding.encode(t, Rounding::NearestTiesEven), 184);
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Linear<const D: u32> {
    factor: Dec32<D>,
    offset: Dec32<D>,
}

impl<const D: u32> Linear<D> {
    /// A coding with this factor and offset. `None` for a zero factor,
    /// which would give every raw value the same meaning.
    /// (A constructor that can refuse is named `new`, as in the standard
    /// library; the `checked_` prefix is kept for arithmetic.)
    pub const fn new(factor: Dec32<D>, offset: Dec32<D>) -> Option<Self> {
        if factor.raw() == 0 {
            None
        } else {
            Some(Self { factor, offset })
        }
    }

    /// The factor: the value of one raw unit. Never zero.
    pub const fn factor(self) -> Dec32<D> {
        self.factor
    }

    /// The offset: the value of the raw integer zero.
    pub const fn offset(self) -> Dec32<D> {
        self.offset
    }

    /// The value of a raw integer, `raw * factor + offset`, exactly. `None`
    /// if it does not fit in `Dec32<D>`.
    ///
    /// The raw integer is an `i64`, which holds every signed or unsigned
    /// field of up to 32 bits (and more).
    pub const fn checked_decode(self, raw: i64) -> Option<Dec32<D>> {
        // A product or a sum that leaves i64 is at least 2^62 away from
        // the i32 range: out of range, whatever the offset.
        let Some(scaled) = raw.checked_mul(self.factor.raw() as i64) else {
            return None;
        };
        let Some(value) = scaled.checked_add(self.offset.raw() as i64) else {
            return None;
        };
        Dec32::from_wide(value)
    }

    /// The raw integer whose value is nearest to `value` in the sense of
    /// `mode`: `round((value - offset) / factor)`. It cannot fail: the
    /// factor is not zero and the quotient is below `2^32` in magnitude.
    ///
    /// `encode(checked_decode(raw), mode) == raw` for every mode. In the
    /// other direction the value of the result differs from `value` by
    /// less than one factor (directed modes) or at most half a factor
    /// (nearest modes); beside the ends of the format that value may
    /// itself not fit, and [`Self::checked_decode`] then returns `None`. With a negative factor the raw integer decreases as the
    /// value increases; `mode` still applies to the quotient.
    #[expect(
        clippy::arithmetic_side_effects,
        reason = "the difference of two i32 is below 2^32 in magnitude; its opposite and that of the factor, an i32, fit"
    )]
    pub const fn encode(self, value: Dec32<D>, mode: Rounding) -> i64 {
        // |value - offset| < 2^32, exact in i64.
        let num = value.raw() as i64 - self.offset.raw() as i64;
        let factor = self.factor.raw() as i64;
        if factor.is_negative() {
            // The same quotient with a positive divisor.
            div_round_pos(-num, -factor, mode)
        } else {
            div_round_pos(num, factor, mode)
        }
    }
}

/// What was received for a signal: a value, or the reason there is none.
///
/// A raw field often reserves codes for "not available" and "error", and
/// the remaining codes have a valid range. Keeping the reason in the type
/// makes it impossible to compute with a value that was never there.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Signal<T> {
    /// A value inside the valid range.
    Valid(T),
    /// The sender has no value (the reserved "not available" code).
    NotAvailable,
    /// The sender reports a fault (the reserved "error" code).
    Error,
    /// The raw integer is outside the valid range of the signal, or its
    /// value does not fit the format.
    OutOfRange,
}

impl<T: Copy> Signal<T> {
    /// The value, if there is one.
    pub const fn valid(self) -> Option<T> {
        match self {
            Signal::Valid(value) => Some(value),
            Signal::NotAvailable | Signal::Error | Signal::OutOfRange => None,
        }
    }

    /// Whether there is a value.
    pub const fn is_valid(self) -> bool {
        matches!(self, Signal::Valid(_))
    }
}

/// The fill written before and after a text of `len` characters in a field
/// of `width`, in that order: together with the text they make `width`
/// characters, or none is written when the text is already that long. A
/// field without an alignment is aligned to the right, as a number is.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "half of pad is at most pad: the difference does not wrap"
)]
pub(crate) const fn padding(
    len: usize,
    width: Option<usize>,
    align: Option<fmt::Alignment>,
) -> (usize, usize) {
    let pad = match width {
        Some(width) => width.saturating_sub(len),
        None => 0,
    };
    match align {
        Some(fmt::Alignment::Left) => (0, pad),
        Some(fmt::Alignment::Center) => (pad / 2, pad - pad / 2),
        Some(fmt::Alignment::Right) | None => (pad, 0),
    }
}

/// The value itself when there is one, written by its own `Display` with
/// the flags of the formatter; otherwise a fixed text: `not available`,
/// `error` or `out of range`.
///
/// The fixed texts honour the width, the fill and the alignment, and are
/// aligned to the right when none is asked, so that they line up with the
/// values in a column. The other flags do not apply to a word and are
/// ignored: a precision never cuts it, and `0` and `+` add nothing.
///
/// ```
/// use safenum::{Dec32, Signal};
/// let speed: Signal<Dec32<1>> = Signal::Valid(Dec32::from_raw(505));
/// assert_eq!(speed.to_string(), "50.5");
/// let absent: Signal<Dec32<1>> = Signal::NotAvailable;
/// assert_eq!(absent.to_string(), "not available");
/// assert_eq!(format!("[{absent:>15}]"), "[  not available]");
/// assert_eq!(format!("[{:<7}]", Signal::<Dec32<1>>::Error), "[error  ]");
/// assert_eq!(Signal::<Dec32<1>>::OutOfRange.to_string(), "out of range");
/// ```
impl<T: fmt::Display> fmt::Display for Signal<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let word = match self {
            Signal::Valid(value) => return value.fmt(f),
            Signal::NotAvailable => "not available",
            Signal::Error => "error",
            Signal::OutOfRange => "out of range",
        };
        let (before, after) = padding(word.len(), f.width(), f.align());
        let fill = f.fill();
        for _ in 0..before {
            f.write_char(fill)?;
        }
        f.write_str(word)?;
        for _ in 0..after {
            f.write_char(fill)?;
        }
        Ok(())
    }
}

/// The description of a signal: its coding, the valid range of the raw
/// integer, and the reserved codes.
///
/// The fields are public: build it as a constant next to the description
/// of the bus. The reserved codes are tested first, so they may lie inside
/// or outside `raw_min..=raw_max`.
///
/// ```
/// use safenum::{Dec32, Linear, Rounding, Signal, SignalDef};
/// // One byte: 0.5 km/h per unit, 0..=250 valid, 254 error, 255 absent.
/// const SPEED: SignalDef<1> = SignalDef {
///     coding: match Linear::new(Dec32::from_raw(5), Dec32::ZERO) {
///         Some(coding) => coding,
///         None => panic!("the factor is not zero"),
///     },
///     raw_min: 0,
///     raw_max: 250,
///     not_available: Some(255),
///     error: Some(254),
/// };
/// assert_eq!(SPEED.decode(100), Signal::Valid(Dec32::from_raw(500))); // 50.0
/// assert_eq!(SPEED.decode(255), Signal::NotAvailable);
/// assert_eq!(SPEED.decode(254), Signal::Error);
/// assert_eq!(SPEED.decode(251), Signal::OutOfRange);
/// assert_eq!(SPEED.checked_encode(Dec32::from_raw(500), Rounding::Floor), Some(100));
/// assert_eq!(SPEED.checked_encode(Dec32::from_raw(1270), Rounding::Floor), None); // 127.0
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SignalDef<const D: u32> {
    /// The factor and offset.
    pub coding: Linear<D>,
    /// The smallest valid raw integer.
    pub raw_min: i64,
    /// The largest valid raw integer.
    pub raw_max: i64,
    /// The raw code that means "not available", if the signal has one.
    pub not_available: Option<i64>,
    /// The raw code that means "error", if the signal has one.
    pub error: Option<i64>,
}

/// Whether `raw` is the reserved code `code`.
const fn is_code(code: Option<i64>, raw: i64) -> bool {
    match code {
        Some(code) => code == raw,
        None => false,
    }
}

impl<const D: u32> SignalDef<D> {
    /// What a received raw integer means. The reserved codes are tested
    /// first ("not available", then "error"), then the range; a raw
    /// integer that passes is decoded exactly. `OutOfRange` also covers a
    /// value that does not fit `Dec32<D>`. A range with
    /// `raw_min > raw_max` accepts nothing.
    pub const fn decode(self, raw: i64) -> Signal<Dec32<D>> {
        if is_code(self.not_available, raw) {
            return Signal::NotAvailable;
        }
        if is_code(self.error, raw) {
            return Signal::Error;
        }
        if raw < self.raw_min || raw > self.raw_max {
            return Signal::OutOfRange;
        }
        match self.coding.checked_decode(raw) {
            Some(value) => Signal::Valid(value),
            None => Signal::OutOfRange,
        }
    }

    /// The raw integer to send for `value`, rounded per `mode`. `None`
    /// unless [`Self::decode`] reads it back as a value: a value is never
    /// turned into "not available" or "error" by rounding, never sent
    /// outside the range, and never rounded onto a raw integer whose own
    /// value does not fit the format.
    pub const fn checked_encode(self, value: Dec32<D>, mode: Rounding) -> Option<i64> {
        let raw = self.coding.encode(value, mode);
        match self.decode(raw) {
            Signal::Valid(_) => Some(raw),
            Signal::NotAvailable | Signal::Error | Signal::OutOfRange => None,
        }
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use std::format;
    use std::string::ToString;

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

    fn linear<const D: u32>(factor: i32, offset: i32) -> Linear<D> {
        match Linear::new(Dec32::from_raw(factor), Dec32::from_raw(offset)) {
            Some(coding) => coding,
            None => unreachable!("a zero factor in a test"),
        }
    }

    #[test]
    fn new_refuses_a_zero_factor() {
        assert_eq!(Linear::<2>::new(Dec32::ZERO, Dec32::from_raw(5)), None);
        let coding = linear::<2>(-75, 4800);
        assert_eq!(coding.factor().raw(), -75);
        assert_eq!(coding.offset().raw(), 4800);
    }

    #[test]
    fn decode_is_exact() {
        // 0.75 per unit from -48: 184 is 90, 0 is -48, 64 is 0.
        let coding = linear::<2>(75, -4800);
        for (raw, want) in [(184, "90.00"), (0, "-48.00"), (64, "0.00"), (-1, "-48.75")] {
            let got = coding.checked_decode(raw).map(|v| v.to_string());
            assert_eq!(got.as_deref(), Some(want), "{raw}");
        }
        // A negative factor.
        let coding = linear::<1>(-5, 1000);
        assert_eq!(coding.checked_decode(3).map(Dec32::raw), Some(985));
        assert_eq!(coding.checked_decode(200).map(Dec32::raw), Some(0));
        assert_eq!(coding.checked_decode(-200).map(Dec32::raw), Some(2000));
    }

    #[test]
    fn decode_range() {
        let (max, min) = (i32::MAX as i64, i32::MIN as i64);
        let plain = linear::<0>(1, 0);
        assert_eq!(plain.checked_decode(max), Some(Dec32::MAX));
        assert_eq!(plain.checked_decode(max + 1), None);
        assert_eq!(plain.checked_decode(min), Some(Dec32::MIN));
        assert_eq!(plain.checked_decode(min - 1), None);
        // The offset brings a raw integer beyond i32 back into range.
        let shifted = linear::<0>(1, -1);
        assert_eq!(shifted.checked_decode(max + 1), Some(Dec32::MAX));
        assert_eq!(shifted.checked_decode(max + 2), None);
        assert_eq!(shifted.checked_decode(min), None);
        let back = linear::<0>(1, i32::MAX);
        assert_eq!(back.checked_decode(2 * min + 1), Some(Dec32::MIN));
        assert_eq!(back.checked_decode(2 * min), None);
        assert_eq!(back.checked_decode(0), Some(Dec32::MAX));
        assert_eq!(back.checked_decode(1), None);
        // The product leaves i64, or the sum does, or neither and the
        // value is only far out of range.
        assert_eq!(linear::<0>(2, 0).checked_decode(i64::MAX), None);
        assert_eq!(linear::<0>(-1, 0).checked_decode(i64::MIN), None);
        assert_eq!(linear::<0>(i32::MIN, 0).checked_decode(i64::MIN), None);
        assert_eq!(linear::<0>(1, 1).checked_decode(i64::MAX), None);
        assert_eq!(linear::<0>(1, -1).checked_decode(i64::MIN), None);
        assert_eq!(linear::<0>(1, 0).checked_decode(i64::MAX), None);
        // The largest factor: only -1, 0 and 1 (with the offset) fit.
        let wide = linear::<9>(i32::MAX, 0);
        assert_eq!(wide.checked_decode(1), Some(Dec32::MAX));
        assert_eq!(wide.checked_decode(2), None);
        assert_eq!(wide.checked_decode(-1).map(Dec32::raw), Some(-i32::MAX));
        assert_eq!(linear::<9>(i32::MIN, 0).checked_decode(-1), None);
        assert_eq!(
            linear::<9>(i32::MIN, -1).checked_decode(-1),
            Some(Dec32::MAX)
        );
    }

    #[test]
    fn encode_rounds_the_quotient() {
        // Factor 4 raw units, offset 10: quarters of a raw integer.
        // Columns as MODES.
        for (factor, value, want) in [
            (4, 12, [0, 1, 0, 1, 0, 1]),
            (4, 8, [-1, 0, 0, -1, 0, 0]),
            (4, 16, [1, 2, 1, 2, 2, 2]),
            (4, 4, [-2, -1, -1, -2, -2, -1]),
            (4, 11, [0, 1, 0, 0, 0, 0]),
            (4, 13, [0, 1, 0, 1, 1, 1]),
            (4, 7, [-1, 0, 0, -1, -1, -1]),
            (4, 18, [2; 6]),
            (4, 10, [0; 6]),
            // A negative factor: the same quotients with the other sign.
            (-4, 12, [-1, 0, 0, -1, 0, 0]),
            (-4, 8, [0, 1, 0, 1, 0, 1]),
            (-4, 16, [-2, -1, -1, -2, -2, -1]),
            (-4, 4, [1, 2, 1, 2, 2, 2]),
            (-4, 13, [-1, 0, 0, -1, -1, -1]),
            (-4, 11, [-1, 0, 0, 0, 0, 0]),
            (-4, 9, [0, 1, 0, 0, 0, 0]),
            (-4, 18, [-2; 6]),
        ] {
            let coding = linear::<1>(factor, 10);
            for (mode, want) in MODES.into_iter().zip(want) {
                let got = coding.encode(Dec32::from_raw(value), mode);
                assert_eq!(got, want, "{value} / {factor} {mode:?}");
            }
        }
        // 0.75 per unit from -48: -47 is one unit and a third.
        let coding = linear::<2>(75, -4800);
        for (mode, want) in MODES.into_iter().zip([1, 2, 1, 1, 1, 1]) {
            assert_eq!(coding.encode(Dec32::from_raw(-4700), mode), want);
        }
    }

    #[test]
    fn encode_extremes() {
        let span = (1i64 << 32) - 1;
        for mode in MODES {
            // The widest difference, with the smallest factors.
            assert_eq!(linear::<0>(1, i32::MIN).encode(Dec32::MAX, mode), span);
            assert_eq!(linear::<0>(-1, i32::MIN).encode(Dec32::MAX, mode), -span);
            assert_eq!(linear::<0>(1, i32::MAX).encode(Dec32::MIN, mode), -span);
            assert_eq!(linear::<0>(-1, i32::MAX).encode(Dec32::MIN, mode), span);
            // The largest factors: MIN / MIN is one, MAX / MIN is just
            // below one in magnitude.
            assert_eq!(linear::<0>(i32::MIN, 0).encode(Dec32::MIN, mode), 1);
            assert_eq!(linear::<0>(i32::MAX, 0).encode(Dec32::MAX, mode), 1);
            assert_eq!(linear::<0>(i32::MAX, 0).encode(Dec32::ZERO, mode), 0);
        }
        // -2^31 / (2^31 - 1) = -1.0000000005. Columns as MODES.
        for (mode, want) in MODES.into_iter().zip([-2, -1, -1, -1, -1, -1]) {
            assert_eq!(linear::<0>(i32::MAX, 0).encode(Dec32::MIN, mode), want);
        }
        // -(2^31 - 1) / 2^31 = -0.9999999995. Columns as MODES.
        for (mode, want) in MODES.into_iter().zip([-1, 0, 0, -1, -1, -1]) {
            assert_eq!(linear::<0>(i32::MIN, 0).encode(Dec32::MAX, mode), want);
        }
    }

    #[test]
    fn encode_inverts_decode() {
        for (factor, offset) in [(75, -4800), (-75, 4800), (1, 0), (-1, 7), (1000, -3)] {
            let coding = linear::<2>(factor, offset);
            for raw in [-1000i64, -3, -1, 0, 1, 2, 184, 65_535, 1_000_000] {
                let Some(value) = coding.checked_decode(raw) else {
                    unreachable!("{raw} fits with {factor} and {offset}");
                };
                for mode in MODES {
                    assert_eq!(coding.encode(value, mode), raw, "{factor} {offset} {raw}");
                }
            }
        }
    }

    #[test]
    fn signal_carries_a_value_or_a_reason() {
        assert_eq!(Signal::Valid(7).valid(), Some(7));
        assert!(Signal::Valid(7).is_valid());
        for none in [Signal::NotAvailable, Signal::Error, Signal::OutOfRange] {
            assert_eq!(none.valid(), None::<i32>);
            assert!(!none.is_valid());
        }
    }

    /// One byte: 0.5 per unit, 2..=250 valid, 254 error, 255 absent.
    fn speed() -> SignalDef<1> {
        SignalDef {
            coding: linear::<1>(5, 0),
            raw_min: 2,
            raw_max: 250,
            not_available: Some(255),
            error: Some(254),
        }
    }

    #[test]
    fn def_decodes_codes_then_range() {
        let def = speed();
        assert_eq!(def.decode(2), Signal::Valid(Dec32::from_raw(10)));
        assert_eq!(def.decode(250), Signal::Valid(Dec32::from_raw(1250)));
        assert_eq!(def.decode(100), Signal::Valid(Dec32::from_raw(500)));
        assert_eq!(def.decode(1), Signal::OutOfRange);
        assert_eq!(def.decode(251), Signal::OutOfRange);
        assert_eq!(def.decode(253), Signal::OutOfRange);
        assert_eq!(def.decode(-1), Signal::OutOfRange);
        assert_eq!(def.decode(254), Signal::Error);
        assert_eq!(def.decode(255), Signal::NotAvailable);
        assert_eq!(def.decode(256), Signal::OutOfRange);
        // Codes inside the range win over the range; absent wins over error.
        let inside = SignalDef {
            not_available: Some(100),
            error: Some(2),
            ..def
        };
        assert_eq!(inside.decode(100), Signal::NotAvailable);
        assert_eq!(inside.decode(2), Signal::Error);
        assert_eq!(inside.decode(3), Signal::Valid(Dec32::from_raw(15)));
        let same = SignalDef {
            error: Some(255),
            ..def
        };
        assert_eq!(same.decode(255), Signal::NotAvailable);
        // No reserved code: everything in the range is a value.
        let bare = SignalDef {
            not_available: None,
            error: None,
            raw_max: 255,
            ..def
        };
        assert_eq!(bare.decode(254), Signal::Valid(Dec32::from_raw(1270)));
        assert_eq!(bare.decode(255), Signal::Valid(Dec32::from_raw(1275)));
        assert_eq!(bare.decode(256), Signal::OutOfRange);
        // In the range of the signal but not of the format.
        let wide = SignalDef {
            raw_min: i64::MIN,
            raw_max: i64::MAX,
            ..bare
        };
        assert_eq!(
            wide.decode(429_496_729),
            Signal::Valid(Dec32::from_raw(2_147_483_645))
        );
        assert_eq!(wide.decode(429_496_730), Signal::OutOfRange);
        assert_eq!(wide.decode(i64::MAX), Signal::OutOfRange);
        assert_eq!(wide.decode(i64::MIN), Signal::OutOfRange);
    }

    #[test]
    fn def_with_an_empty_or_single_range() {
        let def = speed();
        // raw_min > raw_max accepts nothing; the codes still answer.
        let empty = SignalDef {
            raw_min: 10,
            raw_max: 9,
            ..def
        };
        for raw in [8, 9, 10, 11] {
            assert_eq!(empty.decode(raw), Signal::OutOfRange);
        }
        assert_eq!(empty.decode(255), Signal::NotAvailable);
        assert_eq!(empty.decode(254), Signal::Error);
        let one = SignalDef {
            raw_min: 10,
            raw_max: 10,
            ..def
        };
        assert_eq!(one.decode(9), Signal::OutOfRange);
        assert_eq!(one.decode(10), Signal::Valid(Dec32::from_raw(50)));
        assert_eq!(one.decode(11), Signal::OutOfRange);
        for mode in MODES {
            assert_eq!(empty.checked_encode(Dec32::from_raw(50), mode), None);
            assert_eq!(one.checked_encode(Dec32::from_raw(50), mode), Some(10));
            assert_eq!(one.checked_encode(Dec32::from_raw(55), mode), None);
        }
    }

    #[test]
    fn def_with_a_negative_factor() {
        // 100.0 at zero, 0.5 less per unit, 0..=200 valid, 255 absent.
        let def = SignalDef {
            coding: linear::<1>(-5, 1000),
            raw_min: 0,
            raw_max: 200,
            not_available: Some(255),
            error: Some(255),
        };
        assert_eq!(def.decode(0), Signal::Valid(Dec32::from_raw(1000)));
        assert_eq!(def.decode(200), Signal::Valid(Dec32::ZERO));
        assert_eq!(def.decode(201), Signal::OutOfRange);
        // Both codes equal: "not available" is tested first.
        assert_eq!(def.decode(255), Signal::NotAvailable);
        // 99.8 is 0.4 unit: Floor of the quotient is the larger value.
        let v = Dec32::from_raw(998);
        assert_eq!(def.checked_encode(v, Floor), Some(0));
        assert_eq!(def.checked_encode(v, Ceil), Some(1));
        // 100.2 is -0.4 unit, and -27.5 would be the reserved code.
        assert_eq!(def.checked_encode(Dec32::from_raw(1002), Floor), None);
        assert_eq!(def.checked_encode(Dec32::from_raw(1002), Ceil), Some(0));
        for mode in MODES {
            assert_eq!(def.checked_encode(Dec32::from_raw(-275), mode), None);
        }
    }

    #[test]
    fn def_never_sends_what_it_cannot_read() {
        // Thirds of the largest value: rounding up lands on a raw integer
        // whose own value is beyond the format.
        let def = SignalDef {
            coding: linear::<0>(3, 0),
            raw_min: 0,
            raw_max: u32::MAX as i64,
            not_available: None,
            error: None,
        };
        // 2147483647 / 3 = 715827882.33. Columns as MODES.
        let down = Some(715_827_882);
        for (mode, want) in MODES.into_iter().zip([down, None, down, down, down, down]) {
            assert_eq!(def.checked_encode(Dec32::MAX, mode), want, "{mode:?}");
        }
        assert_eq!(def.coding.encode(Dec32::MAX, Ceil), 715_827_883);
        assert_eq!(def.coding.checked_decode(715_827_883), None);
        assert_eq!(def.decode(715_827_883), Signal::OutOfRange);
        assert_eq!(
            def.decode(715_827_882),
            Signal::Valid(Dec32::from_raw(i32::MAX - 1))
        );
    }

    #[test]
    fn def_encodes_values_only() {
        let def = speed();
        let enc = |raw: i32, mode| def.checked_encode(Dec32::from_raw(raw), mode);
        for mode in MODES {
            assert_eq!(enc(10, mode), Some(2));
            assert_eq!(enc(1250, mode), Some(250));
            assert_eq!(enc(5, mode), None);
            assert_eq!(enc(1255, mode), None);
            // 127.0 and 127.5 would be the reserved codes.
            assert_eq!(enc(1270, mode), None);
            assert_eq!(enc(1275, mode), None);
            assert_eq!(enc(-5, mode), None);
        }
        // The rounding decides: 125.2 is 250.4 units, 0.8 is 1.6 units.
        assert_eq!(enc(1252, Floor), Some(250));
        assert_eq!(enc(1252, Ceil), None);
        assert_eq!(enc(1252, NearestTiesEven), Some(250));
        assert_eq!(enc(8, Floor), None);
        assert_eq!(enc(8, Ceil), Some(2));
        assert_eq!(enc(8, NearestTiesAway), Some(2));
        // A code inside the range is never produced.
        let inside = SignalDef {
            not_available: Some(100),
            error: Some(101),
            ..def
        };
        assert_eq!(inside.checked_encode(Dec32::from_raw(500), Floor), None);
        assert_eq!(inside.checked_encode(Dec32::from_raw(505), Floor), None);
        assert_eq!(
            inside.checked_encode(Dec32::from_raw(510), Floor),
            Some(102)
        );
        assert_eq!(inside.checked_encode(Dec32::from_raw(495), Floor), Some(99));
    }

    #[test]
    fn padding_splits_the_field() {
        use fmt::Alignment::{Center, Left, Right};
        // No width, or a text that fills the field: nothing is added.
        for align in [None, Some(Left), Some(Center), Some(Right)] {
            assert_eq!(padding(5, None, align), (0, 0));
            assert_eq!(padding(5, Some(0), align), (0, 0));
            assert_eq!(padding(5, Some(5), align), (0, 0));
            assert_eq!(padding(5, Some(4), align), (0, 0));
            assert_eq!(padding(usize::MAX, Some(3), align), (0, 0));
        }
        // To the right when nothing is asked.
        assert_eq!(padding(5, Some(8), None), (3, 0));
        assert_eq!(padding(5, Some(8), Some(Right)), (3, 0));
        assert_eq!(padding(5, Some(8), Some(Left)), (0, 3));
        // An odd remainder puts the extra fill after the text.
        assert_eq!(padding(5, Some(8), Some(Center)), (1, 2));
        assert_eq!(padding(5, Some(9), Some(Center)), (2, 2));
        assert_eq!(padding(5, Some(6), Some(Center)), (0, 1));
        assert_eq!(padding(0, Some(7), Some(Center)), (3, 4));
        assert_eq!(
            padding(0, Some(usize::MAX), Some(Center)),
            (usize::MAX / 2, usize::MAX / 2 + 1)
        );
        assert_eq!(padding(1, Some(usize::MAX), None), (usize::MAX - 1, 0));
    }

    #[test]
    fn display_of_each_state() {
        type S = Signal<Dec32<2>>;
        let value = S::Valid(Dec32::from_raw(-1234));
        assert_eq!(value.to_string(), "-12.34");
        assert_eq!(S::NotAvailable.to_string(), "not available");
        assert_eq!(S::Error.to_string(), "error");
        assert_eq!(S::OutOfRange.to_string(), "out of range");
        // The words in a field: to the right unless asked otherwise.
        assert_eq!(format!("{:8}", S::Error), "   error");
        assert_eq!(format!("{:>8}", S::Error), "   error");
        assert_eq!(format!("{:<8}", S::Error), "error   ");
        assert_eq!(format!("{:^8}", S::Error), " error  ");
        assert_eq!(format!("{:*^9}", S::Error), "**error**");
        assert_eq!(format!("{:_<14}", S::OutOfRange), "out of range__");
        assert_eq!(format!("{:-^15}", S::NotAvailable), "-not available-");
        assert_eq!(format!("{:15}", S::NotAvailable), "  not available");
        // A field that is too narrow cuts nothing.
        assert_eq!(format!("{:3}", S::OutOfRange), "out of range");
        assert_eq!(format!("{:13}", S::NotAvailable), "not available");
        // Flags that do not apply to a word: the precision does not cut
        // it, the zero flag does not fill with zeros, `+` adds no sign.
        assert_eq!(format!("{:.2}", S::Error), "error");
        assert_eq!(format!("{:8.2}", S::Error), "   error");
        assert_eq!(format!("{:08}", S::Error), "   error");
        assert_eq!(format!("{:+}", S::Error), "error");
        assert_eq!(format!("{:#}", S::Error), "error");
        // A width given as an argument.
        let width = 7;
        assert_eq!(format!("{:>width$}", S::Error), "  error");
    }

    #[test]
    fn display_passes_the_flags_to_the_value() {
        // The value is written by its own Display, flags included.
        for x in [0i32, 7, -7, 1234, i32::MIN, i32::MAX] {
            let s = Signal::Valid(x);
            assert_eq!(format!("{s}"), format!("{x}"));
            assert_eq!(format!("{s:>12}"), format!("{x:>12}"));
            assert_eq!(format!("{s:<12}"), format!("{x:<12}"));
            assert_eq!(format!("{s:*^13}"), format!("{x:*^13}"));
            assert_eq!(format!("{s:+}"), format!("{x:+}"));
            assert_eq!(format!("{s:+012}"), format!("{x:+012}"));
        }
        assert_eq!(format!("{:>6.1}", Signal::Valid("abc")), "     a");
        assert_eq!(format!("{:6}", Signal::Valid("abc")), "abc   ");
        let x = Dec32::<1>::from_raw(505);
        assert_eq!(format!("{}", Signal::Valid(x)), "50.5");
    }
}
