//! The linear coding of `src/signal.rs` on 64 bits: `value = raw * factor
//! + offset` with a factor and an offset held as [`Dec64`], for a signal
//! whose range or resolution needs more than 32 bits. What was received is
//! the same [`Signal`] as for the 32-bit coding.

use crate::{Dec64, Rounding, Signal, convert::div_round_wide_run, int128::fit_i64};

/// A linear coding between a raw integer and a 64-bit decimal value:
/// `value = raw * factor + offset`. The 64-bit form of
/// [`Linear`](crate::Linear), with the same contract.
///
/// Both the factor and the offset are held exactly, with `D` digits, so
/// decoding is exact: there is no rounding in [`Self::checked_decode`].
/// Encoding divides by the factor and takes a [`Rounding`] mode.
///
/// ```
/// use safenum::{Dec64, Linear64, Rounding};
/// // An odometer: 0.001 km per unit, on 40 bits.
/// let coding = Linear64::<3>::new(Dec64::from_raw(1), Dec64::ZERO).unwrap();
/// let d = coding.checked_decode(1_099_511_627_775).unwrap();
/// assert_eq!(d.to_string(), "1099511627.775");
/// assert_eq!(
///     coding.checked_encode(d, Rounding::NearestTiesEven),
///     Some(1_099_511_627_775)
/// );
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Linear64<const D: u32> {
    factor: Dec64<D>,
    offset: Dec64<D>,
}

impl<const D: u32> Linear64<D> {
    /// A coding with this factor and offset. `None` for a zero factor,
    /// which would give every raw value the same meaning.
    pub const fn new(factor: Dec64<D>, offset: Dec64<D>) -> Option<Self> {
        if factor.raw() == 0 {
            None
        } else {
            Some(Self { factor, offset })
        }
    }

    /// The factor: the value of one raw unit. Never zero.
    pub const fn factor(self) -> Dec64<D> {
        self.factor
    }

    /// The offset: the value of the raw integer zero.
    pub const fn offset(self) -> Dec64<D> {
        self.offset
    }

    /// The value of a raw integer, `raw * factor + offset`, exactly. `None`
    /// if it does not fit in `Dec64<D>`.
    ///
    /// The raw integer is an `i64`, which holds every signed field of up
    /// to 64 bits and every unsigned one of up to 63.
    #[expect(
        clippy::arithmetic_side_effects,
        reason = "the product of two i64 is at most 2^126 in magnitude, and the offset adds at most 2^63"
    )]
    pub const fn checked_decode(self, raw: i64) -> Option<Dec64<D>> {
        match fit_i64(raw as i128 * self.factor.raw() as i128 + self.offset.raw() as i128) {
            Some(value) => Some(Dec64::from_raw(value)),
            None => None,
        }
    }

    /// The raw integer whose value is nearest to `value` in the sense of
    /// `mode`: `round((value - offset) / factor)`. `None` if it does not
    /// fit an `i64`, which needs a difference of `2^63` steps or more and
    /// a factor of one or two steps.
    ///
    /// This is where the 64-bit coding differs from the 32-bit one, whose
    /// quotient always fits and whose function is named `encode`.
    ///
    /// `checked_encode(checked_decode(raw), mode) == Some(raw)` for every
    /// mode. In the other direction the value of the result differs from
    /// `value` by less than one factor (directed modes) or at most half a
    /// factor (nearest modes); beside the ends of the format that value
    /// may itself not fit, and [`Self::checked_decode`] then returns
    /// `None`. With a negative factor the raw integer decreases as the
    /// value increases; `mode` still applies to the quotient.
    #[expect(
        clippy::arithmetic_side_effects,
        reason = "the difference of two i64 is below 2^64 in magnitude, and so is its opposite"
    )]
    pub const fn checked_encode(self, value: Dec64<D>, mode: Rounding) -> Option<i64> {
        let num = value.raw() as i128 - self.offset.raw() as i128;
        // The same quotient with a positive divisor, at most 2^63.
        let num = if self.factor.raw().is_negative() {
            -num
        } else {
            num
        };
        fit_i64(div_round_wide_run(
            num,
            self.factor.raw().unsigned_abs(),
            mode,
        ))
    }
}

/// The description of a 64-bit signal: its coding, the valid range of the
/// raw integer, and the reserved codes. The 64-bit form of
/// [`SignalDef`](crate::SignalDef), with the same contract.
///
/// The fields are public: build it as a constant next to the description
/// of the bus. The reserved codes are tested first, so they may lie inside
/// or outside `raw_min..=raw_max`.
///
/// ```
/// use safenum::{Dec64, Linear64, Rounding, Signal, SignalDef64};
/// // A time stamp of 48 bits in microseconds; all ones means "absent".
/// const STAMP: SignalDef64<6> = SignalDef64 {
///     coding: match Linear64::new(Dec64::from_raw(1), Dec64::ZERO) {
///         Some(coding) => coding,
///         None => panic!("the factor is not zero"),
///     },
///     raw_min: 0,
///     raw_max: (1 << 48) - 2,
///     not_available: Some((1 << 48) - 1),
///     error: None,
/// };
/// let t = Dec64::from_raw(86_400_000_000); // one day
/// assert_eq!(STAMP.decode(86_400_000_000), Signal::Valid(t));
/// assert_eq!(STAMP.decode((1 << 48) - 1), Signal::NotAvailable);
/// assert_eq!(STAMP.decode(1 << 48), Signal::OutOfRange);
/// assert_eq!(STAMP.checked_encode(t, Rounding::Floor), Some(86_400_000_000));
/// assert_eq!(STAMP.checked_encode(Dec64::from_raw(-1), Rounding::Floor), None);
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SignalDef64<const D: u32> {
    /// The factor and offset.
    pub coding: Linear64<D>,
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

impl<const D: u32> SignalDef64<D> {
    /// What a received raw integer means. The reserved codes are tested
    /// first ("not available", then "error"), then the range; a raw
    /// integer that passes is decoded exactly. `OutOfRange` also covers a
    /// value that does not fit `Dec64<D>`. A range with
    /// `raw_min > raw_max` accepts nothing.
    pub const fn decode(self, raw: i64) -> Signal<Dec64<D>> {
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
    pub const fn checked_encode(self, value: Dec64<D>, mode: Rounding) -> Option<i64> {
        let Some(raw) = self.coding.checked_encode(value, mode) else {
            return None;
        };
        match self.decode(raw) {
            Signal::Valid(_) => Some(raw),
            Signal::NotAvailable | Signal::Error | Signal::OutOfRange => None,
        }
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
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

    fn linear<const D: u32>(factor: i64, offset: i64) -> Linear64<D> {
        match Linear64::new(Dec64::from_raw(factor), Dec64::from_raw(offset)) {
            Some(coding) => coding,
            None => unreachable!("a zero factor in a test"),
        }
    }

    #[test]
    fn new_refuses_a_zero_factor() {
        assert_eq!(Linear64::<2>::new(Dec64::ZERO, Dec64::from_raw(5)), None);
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
        assert_eq!(coding.checked_decode(3).map(Dec64::raw), Some(985));
        assert_eq!(coding.checked_decode(200).map(Dec64::raw), Some(0));
        assert_eq!(coding.checked_decode(-200).map(Dec64::raw), Some(2000));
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
                let got = coding.checked_encode(Dec64::from_raw(value), mode);
                assert_eq!(got, Some(want), "{value} / {factor} {mode:?}");
            }
        }
        // 0.75 per unit from -48: -47 is one unit and a third.
        let coding = linear::<2>(75, -4800);
        for (mode, want) in MODES.into_iter().zip([1, 2, 1, 1, 1, 1]) {
            assert_eq!(
                coding.checked_encode(Dec64::from_raw(-4700), mode),
                Some(want)
            );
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
                    assert_eq!(
                        coding.checked_encode(value, mode),
                        Some(raw),
                        "{factor} {offset} {raw}"
                    );
                }
            }
        }
    }

    /// One byte: 0.5 per unit, 2..=250 valid, 254 error, 255 absent.
    fn speed() -> SignalDef64<1> {
        SignalDef64 {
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
        assert_eq!(def.decode(2), Signal::Valid(Dec64::from_raw(10)));
        assert_eq!(def.decode(250), Signal::Valid(Dec64::from_raw(1250)));
        assert_eq!(def.decode(100), Signal::Valid(Dec64::from_raw(500)));
        assert_eq!(def.decode(1), Signal::OutOfRange);
        assert_eq!(def.decode(251), Signal::OutOfRange);
        assert_eq!(def.decode(253), Signal::OutOfRange);
        assert_eq!(def.decode(-1), Signal::OutOfRange);
        assert_eq!(def.decode(254), Signal::Error);
        assert_eq!(def.decode(255), Signal::NotAvailable);
        assert_eq!(def.decode(256), Signal::OutOfRange);
        // Codes inside the range win over the range; absent wins over error.
        let inside = SignalDef64 {
            not_available: Some(100),
            error: Some(2),
            ..def
        };
        assert_eq!(inside.decode(100), Signal::NotAvailable);
        assert_eq!(inside.decode(2), Signal::Error);
        assert_eq!(inside.decode(3), Signal::Valid(Dec64::from_raw(15)));
        let same = SignalDef64 {
            error: Some(255),
            ..def
        };
        assert_eq!(same.decode(255), Signal::NotAvailable);
        // No reserved code: everything in the range is a value.
        let bare = SignalDef64 {
            not_available: None,
            error: None,
            raw_max: 255,
            ..def
        };
        assert_eq!(bare.decode(254), Signal::Valid(Dec64::from_raw(1270)));
        assert_eq!(bare.decode(255), Signal::Valid(Dec64::from_raw(1275)));
        assert_eq!(bare.decode(256), Signal::OutOfRange);
        // In the range of the signal but not of the format.
        let wide = SignalDef64 {
            raw_min: i64::MIN,
            raw_max: i64::MAX,
            ..bare
        };
        assert_eq!(
            wide.decode(1_844_674_407_370_955_161),
            Signal::Valid(Dec64::from_raw(i64::MAX - 2))
        );
        assert_eq!(wide.decode(1_844_674_407_370_955_162), Signal::OutOfRange);
        assert_eq!(wide.decode(i64::MAX), Signal::OutOfRange);
        assert_eq!(wide.decode(i64::MIN), Signal::OutOfRange);
    }

    #[test]
    fn def_with_an_empty_or_single_range() {
        let def = speed();
        // raw_min > raw_max accepts nothing; the codes still answer.
        let empty = SignalDef64 {
            raw_min: 10,
            raw_max: 9,
            ..def
        };
        for raw in [8, 9, 10, 11] {
            assert_eq!(empty.decode(raw), Signal::OutOfRange);
        }
        assert_eq!(empty.decode(255), Signal::NotAvailable);
        assert_eq!(empty.decode(254), Signal::Error);
        let one = SignalDef64 {
            raw_min: 10,
            raw_max: 10,
            ..def
        };
        assert_eq!(one.decode(9), Signal::OutOfRange);
        assert_eq!(one.decode(10), Signal::Valid(Dec64::from_raw(50)));
        assert_eq!(one.decode(11), Signal::OutOfRange);
        for mode in MODES {
            assert_eq!(empty.checked_encode(Dec64::from_raw(50), mode), None);
            assert_eq!(one.checked_encode(Dec64::from_raw(50), mode), Some(10));
            assert_eq!(one.checked_encode(Dec64::from_raw(55), mode), None);
        }
    }

    #[test]
    fn def_with_a_negative_factor() {
        // 100.0 at zero, 0.5 less per unit, 0..=200 valid, 255 absent.
        let def = SignalDef64 {
            coding: linear::<1>(-5, 1000),
            raw_min: 0,
            raw_max: 200,
            not_available: Some(255),
            error: Some(255),
        };
        assert_eq!(def.decode(0), Signal::Valid(Dec64::from_raw(1000)));
        assert_eq!(def.decode(200), Signal::Valid(Dec64::ZERO));
        assert_eq!(def.decode(201), Signal::OutOfRange);
        // Both codes equal: "not available" is tested first.
        assert_eq!(def.decode(255), Signal::NotAvailable);
        // 99.8 is 0.4 unit: Floor of the quotient is the larger value.
        let v = Dec64::from_raw(998);
        assert_eq!(def.checked_encode(v, Floor), Some(0));
        assert_eq!(def.checked_encode(v, Ceil), Some(1));
        // 100.2 is -0.4 unit, and -27.5 would be the reserved code.
        assert_eq!(def.checked_encode(Dec64::from_raw(1002), Floor), None);
        assert_eq!(def.checked_encode(Dec64::from_raw(1002), Ceil), Some(0));
        for mode in MODES {
            assert_eq!(def.checked_encode(Dec64::from_raw(-275), mode), None);
        }
    }

    #[test]
    fn def_encodes_values_only() {
        let def = speed();
        let enc = |raw: i64, mode| def.checked_encode(Dec64::from_raw(raw), mode);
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
        let inside = SignalDef64 {
            not_available: Some(100),
            error: Some(101),
            ..def
        };
        assert_eq!(inside.checked_encode(Dec64::from_raw(500), Floor), None);
        assert_eq!(inside.checked_encode(Dec64::from_raw(505), Floor), None);
        assert_eq!(
            inside.checked_encode(Dec64::from_raw(510), Floor),
            Some(102)
        );
        assert_eq!(inside.checked_encode(Dec64::from_raw(495), Floor), Some(99));
    }

    #[test]
    fn decode_range() {
        let plain = linear::<0>(1, 0);
        assert_eq!(plain.checked_decode(i64::MAX), Some(Dec64::MAX));
        assert_eq!(plain.checked_decode(i64::MIN), Some(Dec64::MIN));
        // Beyond what 32 bits hold, exactly.
        let milli = linear::<3>(1_000, -5);
        assert_eq!(
            milli.checked_decode(9_000_000_000_000_000).map(Dec64::raw),
            Some(8_999_999_999_999_999_995)
        );
        // One step beyond either end.
        assert_eq!(linear::<0>(1, 1).checked_decode(i64::MAX), None);
        assert_eq!(
            linear::<0>(1, 1).checked_decode(i64::MAX - 1),
            Some(Dec64::MAX)
        );
        assert_eq!(linear::<0>(1, -1).checked_decode(i64::MIN), None);
        assert_eq!(
            linear::<0>(1, -1).checked_decode(i64::MIN + 1),
            Some(Dec64::MIN)
        );
        // The offset brings a product beyond i64 back into range.
        let back = linear::<0>(2, i64::MIN);
        assert_eq!(
            back.checked_decode(i64::MAX).map(Dec64::raw),
            Some(i64::MAX - 1)
        );
        assert_eq!(back.checked_decode(0), Some(Dec64::MIN));
        assert_eq!(back.checked_decode(-1), None);
        let down = linear::<0>(-2, i64::MAX);
        assert_eq!(
            down.checked_decode(i64::MAX).map(Dec64::raw),
            Some(-i64::MAX)
        );
        assert_eq!(down.checked_decode(0), Some(Dec64::MAX));
        assert_eq!(down.checked_decode(-1), None);
        // The product alone is out of range, by one step or by far.
        assert_eq!(linear::<0>(2, 0).checked_decode(i64::MAX), None);
        assert_eq!(linear::<0>(-1, 0).checked_decode(i64::MIN), None);
        assert_eq!(
            linear::<0>(-1, 0).checked_decode(-i64::MAX),
            Some(Dec64::MAX)
        );
        assert_eq!(linear::<0>(i64::MIN, 0).checked_decode(i64::MIN), None);
        assert_eq!(
            linear::<0>(i64::MIN, i64::MIN).checked_decode(i64::MIN),
            None
        );
        assert_eq!(
            linear::<0>(i64::MAX, i64::MAX).checked_decode(i64::MAX),
            None
        );
        // The largest factor: only -1, 0 and 1 (with the offset) fit.
        let wide = linear::<18>(i64::MAX, 0);
        assert_eq!(wide.checked_decode(1), Some(Dec64::MAX));
        assert_eq!(wide.checked_decode(2), None);
        assert_eq!(wide.checked_decode(-1).map(Dec64::raw), Some(-i64::MAX));
        assert_eq!(linear::<18>(i64::MIN, 0).checked_decode(-1), None);
        assert_eq!(
            linear::<18>(i64::MIN, 0).checked_decode(1),
            Some(Dec64::MIN)
        );
        assert_eq!(
            linear::<18>(i64::MIN, -1).checked_decode(-1),
            Some(Dec64::MAX)
        );
    }

    #[test]
    fn encode_extremes() {
        let (max, min) = (Some(i64::MAX), Some(i64::MIN));
        for mode in MODES {
            // The widest difference, 2^64 - 1 steps, does not fit with a
            // factor of one step.
            assert_eq!(
                linear::<0>(1, i64::MIN).checked_encode(Dec64::MAX, mode),
                None
            );
            assert_eq!(
                linear::<0>(-1, i64::MIN).checked_encode(Dec64::MAX, mode),
                None
            );
            assert_eq!(
                linear::<0>(1, i64::MAX).checked_encode(Dec64::MIN, mode),
                None
            );
            assert_eq!(
                linear::<0>(-1, i64::MAX).checked_encode(Dec64::MIN, mode),
                None
            );
            // The ends of the raw range, reached exactly.
            assert_eq!(linear::<0>(1, 0).checked_encode(Dec64::MAX, mode), max);
            assert_eq!(linear::<0>(1, 0).checked_encode(Dec64::MIN, mode), min);
            assert_eq!(linear::<0>(-1, -1).checked_encode(Dec64::MAX, mode), min);
            assert_eq!(linear::<0>(-1, 0).checked_encode(Dec64::MIN, mode), None);
            assert_eq!(linear::<0>(1, -1).checked_encode(Dec64::MAX, mode), None);
            // The largest factors: MIN / MIN is one, MAX / MAX too.
            assert_eq!(
                linear::<0>(i64::MIN, 0).checked_encode(Dec64::MIN, mode),
                Some(1)
            );
            assert_eq!(
                linear::<0>(i64::MAX, 0).checked_encode(Dec64::MAX, mode),
                Some(1)
            );
            assert_eq!(
                linear::<0>(i64::MAX, 0).checked_encode(Dec64::ZERO, mode),
                Some(0)
            );
        }
        // (2^64 - 1) / 2 = 2^63 - 1/2: a tie between the last raw integer
        // and the first that does not fit. Columns as MODES.
        let coding = linear::<0>(2, i64::MIN);
        for (mode, want) in MODES.into_iter().zip([max, None, max, None, None, None]) {
            assert_eq!(coding.checked_encode(Dec64::MAX, mode), want, "{mode:?}");
        }
        // -(2^63 - 1/2), with a negative factor: every mode fits.
        let coding = linear::<0>(-2, i64::MIN);
        let near = Some(-i64::MAX);
        for (mode, want) in MODES.into_iter().zip([min, near, near, min, min, near]) {
            assert_eq!(coding.checked_encode(Dec64::MAX, mode), want, "{mode:?}");
        }
        // -2^63 / (2^63 - 1) is just below -1. Columns as MODES.
        for (mode, want) in MODES.into_iter().zip([-2, -1, -1, -1, -1, -1]) {
            let got = linear::<0>(i64::MAX, 0).checked_encode(Dec64::MIN, mode);
            assert_eq!(got, Some(want));
        }
        // -(2^63 - 1) / 2^63 is just above -1. Columns as MODES.
        for (mode, want) in MODES.into_iter().zip([-1, 0, 0, -1, -1, -1]) {
            let got = linear::<0>(i64::MIN, 0).checked_encode(Dec64::MAX, mode);
            assert_eq!(got, Some(want));
        }
    }

    #[test]
    fn def_never_sends_what_it_cannot_read() {
        // Thirds of the largest value: rounding up lands on a raw integer
        // whose own value is beyond the format.
        let def = SignalDef64 {
            coding: linear::<0>(3, 0),
            raw_min: 0,
            raw_max: i64::MAX,
            not_available: None,
            error: None,
        };
        // (2^63 - 1) / 3 = 3074457345618258602.33. Columns as MODES.
        let down = Some(3_074_457_345_618_258_602);
        for (mode, want) in MODES.into_iter().zip([down, None, down, down, down, down]) {
            assert_eq!(def.checked_encode(Dec64::MAX, mode), want, "{mode:?}");
        }
        assert_eq!(
            def.coding.checked_encode(Dec64::MAX, Ceil),
            Some(3_074_457_345_618_258_603)
        );
        assert_eq!(def.coding.checked_decode(3_074_457_345_618_258_603), None);
        assert_eq!(def.decode(3_074_457_345_618_258_603), Signal::OutOfRange);
        assert_eq!(
            def.decode(3_074_457_345_618_258_602),
            Signal::Valid(Dec64::from_raw(i64::MAX - 1))
        );
        // A quotient that leaves the raw integer is no raw integer.
        let def = SignalDef64 {
            coding: linear::<0>(1, i64::MIN),
            raw_min: i64::MIN,
            raw_max: i64::MAX,
            not_available: None,
            error: None,
        };
        for mode in MODES {
            assert_eq!(def.checked_encode(Dec64::MAX, mode), None);
            assert_eq!(
                def.checked_encode(Dec64::from_raw(-1), mode),
                Some(i64::MAX)
            );
            assert_eq!(def.checked_encode(Dec64::ZERO, mode), None);
        }
    }
}
