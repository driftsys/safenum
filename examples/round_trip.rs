//! Task: a temperature between -300.00 and 300.00, defined to two decimals,
//! is computed on in binary and sent back in decimal. Choose the binary
//! format, and show that going there and back changes no value.
//!
//! Formats: `Dec32<2>` is given. For `Fx32<F>` the range needs
//! `2^(31-F) > 300`, so `F <= 22`, and the round trip needs `2^F > 10^2`,
//! so `F >= 7` (docs/guide/choosing.md, docs/math/round-trip.md). `F = 22`
//! takes all the margin the range leaves.
//!
//! Error: none for the round trip, with a nearest mode. The theorem says so
//! for every value; this program also checks each of the 60 001 values.
//! With `F = 6` the theorem does not hold, and the program finds a value
//! that does not come back.
//!
//! Run with `cargo run --example round_trip`.

use safenum::{Dec32, Fx32, Rounding};

type Celsius = Dec32<2>;

const MODE: Rounding = Rounding::NearestTiesEven;
const LIMIT: i32 = 30_000; // 300.00

/// How many values of the range come back changed through `Fx32<F>`.
fn changed<const F: u32>() -> Option<u32> {
    let mut count = 0;
    for raw in -LIMIT..=LIMIT {
        let there: Fx32<F> = Celsius::from_raw(raw).checked_to_fx(MODE)?;
        let back: Celsius = there.checked_to_dec(MODE)?;
        if back.raw() != raw {
            count += 1;
        }
    }
    Some(count)
}

pub fn main() {
    // F = 22: every value comes back.
    assert_eq!(changed::<22>(), Some(0));

    // F = 7 is the smallest format that still does: 2^7 = 128 > 100.
    assert_eq!(changed::<7>(), Some(0));

    // F = 6 does not: 2^6 = 64 steps cannot tell 100 values apart.
    assert!(changed::<6>().is_some_and(|count| count > 0));

    // F = 23 fails the range instead: 300 does not fit below 2^8.
    assert_eq!(changed::<23>(), None);

    println!("Dec32<2> within ±300.00 round-trips through Fx32<F> for F in 7..=22");
}
