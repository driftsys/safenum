//! Task: decode an engine speed from a 16-bit raw field, check that it is
//! valid, and smooth it with a first-order low-pass filter.
//!
//! Formats: the signal is `raw * 0.25` rpm, so the decoded value is a
//! `Dec32<2>`. The filter works in `Fx32<16>`: the largest value, 16 063.75,
//! is below `2^15`, and `2^16 > 10^2`
//! (docs/guide/choosing.md).
//!
//! Error: decoding is exact. A multiple of 0.25 is exact in binary, so the
//! conversion to `Fx32<16>` is exact here. The filter keeps its state
//! exactly (docs/math/filters.md). The only rounding is the conversion of
//! the output back to two decimal digits: at most 0.005 rpm.
//!
//! Run with `cargo run --example signal_filter`.

use safenum::{Dec32, Fx32, Linear, LowPass, Rounding, Signal, SignalDef};

type Rpm = Dec32<2>;
type Q16 = Fx32<16>;

const MODE: Rounding = Rounding::NearestTiesEven;

/// Engine speed: 0.25 rpm per bit, no offset; 0xFFFF means "not available"
/// and 0xFFFE "error".
const ENGINE_SPEED: SignalDef<2> = SignalDef {
    coding: match Linear::new(Rpm::from_raw(25), Rpm::ZERO) {
        Some(coding) => coding,
        None => panic!("a zero factor"),
    },
    raw_min: 0,
    raw_max: 64_255,
    not_available: Some(0xFFFF),
    error: Some(0xFFFE),
};

/// The filtered speed after the frames, or `None` if nothing valid came.
fn filtered(frames: &[i64]) -> Option<Rpm> {
    let mut filter: Option<LowPass<16>> = None;
    for &raw in frames {
        // An invalid frame is skipped: the filter keeps its last output.
        let Signal::Valid(speed) = ENGINE_SPEED.decode(raw) else {
            continue;
        };
        let sample: Q16 = speed.checked_to_fx(MODE)?;
        match filter.as_mut() {
            // The first valid sample is the starting point.
            None => filter = Some(LowPass::new(2, sample, MODE)?),
            Some(filter) => {
                filter.update(sample);
            }
        }
    }
    filter?.value().checked_to_dec(MODE)
}

pub fn main() {
    // The reserved codes and the range are told apart.
    assert_eq!(
        ENGINE_SPEED.decode(3200),
        Signal::Valid(Rpm::from_raw(80_000))
    );
    assert_eq!(ENGINE_SPEED.decode(0xFFFF), Signal::NotAvailable);
    assert_eq!(ENGINE_SPEED.decode(0xFFFE), Signal::Error);
    assert_eq!(ENGINE_SPEED.decode(64_256), Signal::OutOfRange);

    // 800.00, (not available), 801.00, 803.00 rpm with y <- y + (x - y) / 4:
    // 800, then 800.25, then 800.25 + 2.75 / 4 = 800.9375, printed 800.94.
    let speed = filtered(&[3200, 0xFFFF, 3204, 3212]);
    assert_eq!(speed, Some(Rpm::from_raw(80_094)));

    // Nothing valid: no value, and no default invented.
    assert_eq!(filtered(&[0xFFFF, 0xFFFE]), None);

    if let Some(speed) = speed {
        println!("filtered engine speed: {speed} rpm");
    }
}
