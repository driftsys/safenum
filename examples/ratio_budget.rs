//! Task: compute a fuel consumption in L/100 km from a fuel flow in L/h
//! (three decimals) and a speed in km/h (one decimal), to two decimals, and
//! state the error of the result.
//!
//! Formats: `Dec32<3>` for the flow, `Dec32<1>` for the speed, `Dec32<2>`
//! for the result. Nothing leaves decimal, so no change of base occurs.
//!
//! Error: the order of the operations decides the budget
//! (docs/math/errors.md).
//!
//! - Multiply by 100 first, which is exact, then divide once into the
//!   output format: one rounding, at most 0.005 L/100 km.
//! - Divide first into five decimals, multiply by 100, then round to two
//!   decimals: the first rounding (at most 0.000005) is multiplied by 100
//!   and a second one is added: at most 0.0005 + 0.005 = 0.0055.
//!
//! Run with `cargo run --example ratio_budget`.

use safenum::{Dec32, Rounding};

type Flow = Dec32<3>; // L/h
type Speed = Dec32<1>; // km/h
type Consumption = Dec32<2>; // L/100 km

const MODE: Rounding = Rounding::NearestTiesEven;

/// One rounding: `(flow * 100) / speed`, rounded into the output format.
fn consumption(flow: Flow, speed: Speed) -> Option<Consumption> {
    flow.checked_mul_int(100)?.checked_div_to(speed, MODE)
}

/// Two roundings: `flow / speed` to five decimals, times 100, to two.
fn consumption_two_steps(flow: Flow, speed: Speed) -> Option<Consumption> {
    let per_km: Dec32<5> = flow.checked_div_to(speed, MODE)?;
    per_km.checked_mul_int(100)?.checked_rescale(MODE)
}

pub fn main() {
    // 12.345 L/h at 87.5 km/h: 1234.5 / 87.5 = 14.10857..., so 14.11.
    let flow = Flow::from_raw(12_345);
    let speed = Speed::from_raw(875);
    assert_eq!(consumption(flow, speed), Some(Consumption::from_raw(1411)));

    // The two-step form agrees here: 0.14109 * 100 = 14.109, so 14.11.
    assert_eq!(
        consumption_two_steps(flow, speed),
        Some(Consumption::from_raw(1411))
    );

    // It does not always. 0.001 L/h at 2.2 km/h is 0.04545... L/100 km.
    // One rounding gives 0.05, off by 0.00455: within 0.005. In two steps
    // the quotient 0.000454... becomes 0.00045, then 0.04500 is a tie that
    // goes to the even 0.04, off by 0.00545: beyond 0.005, within 0.0055.
    let (flow, speed) = (Flow::from_raw(1), Speed::from_raw(22));
    assert_eq!(consumption(flow, speed), Some(Consumption::from_raw(5)));
    assert_eq!(
        consumption_two_steps(flow, speed),
        Some(Consumption::from_raw(4))
    );

    // A standing vehicle has no consumption per distance: the division by
    // zero is a `None` the caller sees, not a panic.
    assert_eq!(consumption(flow, Speed::ZERO), None);

    // An overflow is a `None` too: 30 000 L/h at 0.1 km/h does not fit.
    assert_eq!(
        consumption(Flow::from_raw(30_000_000), Speed::from_raw(1)),
        None
    );

    println!("12.345 L/h at 87.5 km/h: 14.11 L/100 km, within 0.005");
}
