//! The `defmt` feature: the bytes each type hands to the logger.
//!
//! `defmt` sends a frame, not a text: the index of the format string, then
//! the arguments. Its `unstable-test` feature replaces the logger of the
//! target by a buffer and the index by a counter, so that a test reads the
//! frame. What a test cannot read is the format string itself, which lives
//! in the symbol table of the firmware: the strings are in `src/defmt.rs`.
#![cfg(feature = "defmt")]

mod common;

use common::decimal_text_ref;
use defmt::Format;
use defmt::export::{fetch_bytes, fetch_string_index, make_formatter};
use proptest::prelude::*;
use safenum::{Dec32, Dec64, Fx32, Fx64, FxDisplay, ParseDecError, Rounding, Signal};

const MODES: [Rounding; 6] = [
    Rounding::Floor,
    Rounding::Ceil,
    Rounding::Trunc,
    Rounding::NearestTiesAway,
    Rounding::NearestTiesEven,
    Rounding::NearestTiesUp,
];

/// The arguments `value` logs: its frame, less the index of its one format
/// string, which must be the next index.
fn logged<T: Format>(value: &T) -> Vec<u8> {
    let _ = fetch_bytes();
    let index = fetch_string_index();
    value.format(make_formatter());
    let frame = fetch_bytes();
    assert_eq!(frame[..2], index.to_le_bytes(), "the format string");
    assert_eq!(
        fetch_string_index(),
        index.wrapping_add(1),
        "one format string"
    );
    frame[2..].to_vec()
}

/// The arguments of a frame whose only argument is the text `text`: its
/// length in four bytes, then its bytes.
fn as_str(text: &str) -> Vec<u8> {
    let mut out = (text.len() as u32).to_le_bytes().to_vec();
    out.extend_from_slice(text.as_bytes());
    out
}

#[test]
fn dec32_logs_its_text() {
    assert_eq!(logged(&Dec32::<2>::from_raw(1234)), as_str("12.34"));
    assert_eq!(logged(&Dec32::<2>::from_raw(-5)), as_str("-0.05"));
    assert_eq!(logged(&Dec32::<0>::from_raw(0)), as_str("0"));
    assert_eq!(logged(&Dec32::<0>::MIN), as_str("-2147483648"));
    assert_eq!(logged(&Dec32::<9>::MIN), as_str("-2.147483648"));
    assert_eq!(logged(&Dec32::<1>::MAX), as_str("214748364.7"));
}

#[test]
fn dec64_logs_its_text() {
    assert_eq!(logged(&Dec64::<3>::from_raw(-1500)), as_str("-1.500"));
    assert_eq!(logged(&Dec64::<0>::MIN), as_str("-9223372036854775808"));
    assert_eq!(logged(&Dec64::<18>::MIN), as_str("-9.223372036854775808"));
    assert_eq!(logged(&Dec64::<1>::MAX), as_str("922337203685477580.7"));
}

#[test]
fn fx_logs_its_format_and_its_raw_integer() {
    let mut want = 24u32.to_le_bytes().to_vec();
    want.extend_from_slice(&8_388_608i32.to_le_bytes());
    assert_eq!(logged(&Fx32::<24>::from_raw(8_388_608)), want);

    let mut want = 0u32.to_le_bytes().to_vec();
    want.extend_from_slice(&i32::MIN.to_le_bytes());
    assert_eq!(logged(&Fx32::<0>::MIN), want);

    let mut want = 32u32.to_le_bytes().to_vec();
    want.extend_from_slice(&6_442_450_944i64.to_le_bytes());
    assert_eq!(logged(&Fx64::<32>::from_raw(6_442_450_944)), want);

    let mut want = 62u32.to_le_bytes().to_vec();
    want.extend_from_slice(&i64::MIN.to_le_bytes());
    assert_eq!(logged(&Fx64::<62>::MIN), want);
}

#[test]
fn fx_display_logs_its_rounded_text() {
    // 1/3 in Q16 is 21845 / 65536 = 0.33332824...
    let third = Fx32::<16>::from_raw(21845);
    let text: [(Rounding, &str); 6] = [
        (Rounding::Floor, "0.3333"),
        (Rounding::Ceil, "0.3334"),
        (Rounding::Trunc, "0.3333"),
        (Rounding::NearestTiesAway, "0.3333"),
        (Rounding::NearestTiesEven, "0.3333"),
        (Rounding::NearestTiesUp, "0.3333"),
    ];
    for (mode, want) in text {
        assert_eq!(logged(&third.display::<4>(mode)), as_str(want), "{mode:?}");
    }
    // -0.5 to no digit: the six modes differ.
    let half = Fx32::<1>::from_raw(-1);
    let text: [(Rounding, &str); 6] = [
        (Rounding::Floor, "-1"),
        (Rounding::Ceil, "0"),
        (Rounding::Trunc, "0"),
        (Rounding::NearestTiesAway, "-1"),
        (Rounding::NearestTiesEven, "0"),
        (Rounding::NearestTiesUp, "0"),
    ];
    for (mode, want) in text {
        assert_eq!(logged(&half.display::<0>(mode)), as_str(want), "{mode:?}");
    }
    // The longest text: twenty-one bytes.
    let low: FxDisplay<9> = Fx32::<0>::MIN.display(Rounding::Trunc);
    assert_eq!(logged(&low), as_str("-2147483648.000000000"));
}

#[test]
fn names_log_no_argument() {
    for mode in MODES {
        assert_eq!(logged(&mode), [], "{mode:?}");
    }
    for error in [
        ParseDecError::Invalid,
        ParseDecError::TooManyDigits,
        ParseDecError::OutOfRange,
    ] {
        assert_eq!(logged(&error), [], "{error:?}");
    }
    for signal in [
        Signal::<Dec32<2>>::NotAvailable,
        Signal::Error,
        Signal::OutOfRange,
    ] {
        assert_eq!(logged(&signal), [], "{signal:?}");
    }
}

#[test]
fn valid_signal_logs_its_value() {
    // `{}` sends the value as `defmt` sends any `Format` argument: the
    // index of the sequence tag, the frame of the value, a terminator.
    let _ = fetch_bytes();
    let index = fetch_string_index();
    Signal::Valid(Dec32::<2>::from_raw(1234)).format(make_formatter());
    let mut want = Vec::new();
    want.extend_from_slice(&index.to_le_bytes()); // "Valid({})"
    want.extend_from_slice(&index.wrapping_add(1).to_le_bytes()); // the tag
    want.extend_from_slice(&index.wrapping_add(2).to_le_bytes()); // "{=str}"
    want.extend_from_slice(&as_str("12.34"));
    want.extend_from_slice(&0u16.to_le_bytes());
    assert_eq!(fetch_bytes(), want);

    let _ = fetch_bytes();
    let index = fetch_string_index();
    Signal::Valid(Fx64::<3>::from_raw(-9)).format(make_formatter());
    let mut want = Vec::new();
    want.extend_from_slice(&index.to_le_bytes());
    want.extend_from_slice(&index.wrapping_add(1).to_le_bytes());
    want.extend_from_slice(&index.wrapping_add(2).to_le_bytes());
    want.extend_from_slice(&3u32.to_le_bytes());
    want.extend_from_slice(&(-9i64).to_le_bytes());
    want.extend_from_slice(&0u16.to_le_bytes());
    assert_eq!(fetch_bytes(), want);
}

/// Edge values of a 64-bit word: both ends, zero, and each power of ten
/// with its neighbours, of both signs.
fn edges() -> Vec<i64> {
    let mut out = vec![0, i64::MIN, i64::MIN + 1, i64::MAX, i64::MAX - 1];
    let mut power: i64 = 1;
    loop {
        for value in [power - 1, power, power + 1] {
            out.push(value);
            out.push(-value);
        }
        match power.checked_mul(10) {
            Some(next) => power = next,
            None => return out,
        }
    }
}

fn dec_grid<const D: u32>() {
    for wide in edges() {
        let raw = wide as i32;
        let want = decimal_text_ref(i128::from(raw), D);
        assert_eq!(logged(&Dec32::<D>::from_raw(raw)), as_str(&want));
    }
}

fn dec64_grid<const D: u32>() {
    for raw in edges() {
        let want = decimal_text_ref(i128::from(raw), D);
        assert_eq!(logged(&Dec64::<D>::from_raw(raw)), as_str(&want));
    }
}

fn fx_display_grid<const DIGITS: u32, const F: u32>() {
    for wide in edges() {
        let raw = wide as i32;
        for mode in MODES {
            let shown: FxDisplay<DIGITS> = Fx32::<F>::from_raw(raw).display(mode);
            let scaled =
                common::exact_round(i128::from(raw) * 10i128.pow(DIGITS), 1i128 << F, mode);
            let want = decimal_text_ref(scaled, DIGITS);
            assert_eq!(logged(&shown), as_str(&want), "{raw} Q{F} {mode:?}");
        }
    }
}

fn fx_grid<const F: u32>() {
    for wide in edges() {
        let raw = wide as i32;
        let mut want = F.to_le_bytes().to_vec();
        want.extend_from_slice(&raw.to_le_bytes());
        assert_eq!(logged(&Fx32::<F>::from_raw(raw)), want);
    }
}

fn fx64_grid<const F: u32>() {
    for raw in edges() {
        let mut want = F.to_le_bytes().to_vec();
        want.extend_from_slice(&raw.to_le_bytes());
        assert_eq!(logged(&Fx64::<F>::from_raw(raw)), want);
    }
}

macro_rules! each { ($f:ident, [$($a:literal),*]) => { $( $f::<$a>(); )* }; }
macro_rules! cross {
    ($f:ident, [$($a:literal),*], $b:tt) => { $( cross!(@row $f, $a, $b); )* };
    (@row $f:ident, $a:literal, [$($b:literal),*]) => { $( $f::<$a, $b>(); )* };
}

#[test]
fn grid_defmt() {
    each!(dec_grid, [0, 1, 2, 3, 4, 5, 6, 7, 8, 9]);
    each!(
        dec64_grid,
        [
            0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18
        ]
    );
    cross!(
        fx_display_grid,
        [0, 1, 2, 3, 4, 5, 6, 7, 8, 9],
        [0, 1, 8, 15, 16, 24, 30]
    );
    each!(fx_grid, [0, 1, 8, 16, 24, 30]);
    each!(fx64_grid, [0, 1, 16, 32, 48, 62]);
}

proptest! {
    #[test]
    fn dec32_logs_what_display_writes(raw in any::<i32>()) {
        let value = Dec32::<4>::from_raw(raw);
        prop_assert_eq!(logged(&value), as_str(&value.to_string()));
        prop_assert_eq!(value.to_string(), decimal_text_ref(i128::from(raw), 4));
    }

    #[test]
    fn dec64_logs_what_display_writes(raw in any::<i64>()) {
        let value = Dec64::<7>::from_raw(raw);
        prop_assert_eq!(logged(&value), as_str(&value.to_string()));
        prop_assert_eq!(value.to_string(), decimal_text_ref(i128::from(raw), 7));
    }

    #[test]
    fn fx_display_logs_what_display_writes(raw in any::<i32>(), mode in 0usize..6) {
        let shown: FxDisplay<6> = Fx32::<16>::from_raw(raw).display(MODES[mode]);
        prop_assert_eq!(logged(&shown), as_str(&shown.to_string()));
    }

    #[test]
    fn fx_logs_its_raw_integer(raw in any::<i32>(), wide in any::<i64>()) {
        let mut want = 16u32.to_le_bytes().to_vec();
        want.extend_from_slice(&raw.to_le_bytes());
        prop_assert_eq!(logged(&Fx32::<16>::from_raw(raw)), want);
        let mut want = 40u32.to_le_bytes().to_vec();
        want.extend_from_slice(&wide.to_le_bytes());
        prop_assert_eq!(logged(&Fx64::<40>::from_raw(wide)), want);
    }
}
