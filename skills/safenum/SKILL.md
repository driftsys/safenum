---
name: safenum
description: Write or review Rust code that uses the safenum crate (Dec32, Fx32, Dec64, Fx64, Rounding, Linear, SignalDef, LowPass, MovingAverage, Integrator). Use when choosing a fixed-point format, converting between decimal and binary, picking a rounding mode, handling overflow, stating the error bound of a computation, or weighing precision against cost on a processor without a floating-point unit.
---

# Using SafeNum

SafeNum is exact fixed-point arithmetic: a value is an integer with a scale
fixed in its type. `Dec32<D>` and `Dec64<D>` are decimal (`raw / 10^D`),
`Fx32<F>` and `Fx64<F>` are binary (`raw / 2^F`). There is no operator, no
float, no panic. Every operation that can round takes a `Rounding`; every
operation that can overflow is `checked_` (returns `None`) or `saturating_`
(clamps).

`reference/api.md` lists the signatures. Follow the six steps in order. The
figures come from the book in `docs/`; the page is named each time, and the book
wins if the two disagree.

## 1. Take the decimal format from the specification

`D` is not a choice. It is the resolution of the quantity as its owner defined
it: a signal database, a regulation, a display. Then check the range.

- `Dec32<D>`: `D` from 0 to 9, raw value in `i32`. Largest value
  `2 147 483 647 / 10^D` (`docs/guide/choosing.md`).
- `Dec64<D>`: `D` from 0 to 18, raw value in `i64` (`docs/math/wide.md`).

A raw field with a factor and an offset is a `Linear<D>`; with a valid range and
reserved codes it is a `SignalDef<D>`. Decoding is exact.

## 2. Stay in decimal unless the computation needs binary

Sums, differences, comparisons, products and quotients by an integer, and
decimal products are exact or rounded once in decimal. Cross to binary for a
filter, a transcendental function, or a loop of products, and then:

**cross once, compute, cross back once.** Each crossing is a rounding.

## 3. Choose the binary format: range, then round trip, then margin

For `Fx32<F>`, `F` from 0 to 30 (`docs/guide/choosing.md`):

1. **Range.** The largest magnitude, intermediates included, is below
   `2^(31-F)`.
2. **Round trip.** If the value comes from and returns to `Dec32<D>`:
   `2^F > 10^D` with a nearest mode, `2^F >= 2 * 10^D` with a directed one
   (`docs/math/round-trip.md`).
3. **Margin.** Among the `F` left, take the largest: each extra bit halves the
   error the computation adds (`docs/math/errors.md`).

If 1 and 2 cannot both hold, use `Dec64`/`Fx64` (`F` up to 62), keep the
computation in decimal, or accept a stated loss. The 64-bit types have the
arithmetic and the conversions, not the mathematical functions, and cost several
times more (`reference/operations.md`).

```rust
use safenum::{Dec32, Fx32, Rounding};

// Speed, 0 to 655.35 km/h in steps of 0.01: Dec32<2>.
// Range: 2^(31-F) > 656, so F <= 21. Round trip: 2^F > 100, so F >= 7.
// Fx32<16> leaves a range of 32 768 and nine bits of margin.
let mode = Rounding::NearestTiesEven;
let speed = Dec32::<2>::from_raw(65_535);
let Some(binary) = speed.checked_to_fx::<16>(mode) else {
    return;
};
assert_eq!(binary.checked_to_dec::<2>(mode), Some(speed));
```

## 4. Count the roundings and state the bound

Write `u` for the unit of a rounding: 1/2 with a nearest mode, 1 with a directed
mode. An operation whose result has step `s` adds at most `u * s`
(`docs/math/errors.md`). Then:

- a sum or difference carries the errors of its terms and adds none;
- a product by an integer `k` multiplies the incoming error by `k`;
- a rounded product scales the error of each factor by the other factor, and
  adds one rounding;
- a division by `y` multiplies the incoming error by `1 / |y|`: small divisors
  amplify;
- a conversion or a rescale adds one rounding.

Say the total in a comment, and compare it with the resolution the result needs.
To lower it, remove a rounding before adding bits:

- **Name the output format.** `checked_mul_to` and `checked_div_to` round once
  into the format you want. A product followed by a rescale rounds twice.
- **Do the exact operations first.** Multiply by an integer before dividing, not
  after.

```rust
use safenum::{Dec32, Rounding};

// L/100 km from L/h (three decimals) and km/h (one decimal), to two decimals.
// (flow * 100) is exact, then one division: error at most 0.005.
// Dividing first into five decimals and multiplying by 100 would give
// 0.0005 + 0.005 = 0.0055.
fn consumption(flow: Dec32<3>, speed: Dec32<1>) -> Option<Dec32<2>> {
    flow.checked_mul_int(100)?
        .checked_div_to(speed, Rounding::NearestTiesEven)
}

let flow = Dec32::<3>::from_raw(12_345);
let speed = Dec32::<1>::from_raw(875);
assert_eq!(consumption(flow, speed), Some(Dec32::from_raw(1411)));
assert_eq!(consumption(flow, Dec32::ZERO), None); // not a panic
```

## 5. Choose each rounding mode for its purpose

| Purpose                                         | Mode                                           |
| ----------------------------------------------- | ---------------------------------------------- |
| Inside a computation, an accumulation, a filter | `NearestTiesEven`: no bias                     |
| A limit or a threshold                          | `Floor` or `Ceil`, toward the safe side        |
| A value displayed or transmitted                | the mode its specification gives               |
| A bound that must hold for certain              | `Floor` for a lower bound, `Ceil` for an upper |

Do not pass `NearestTiesEven` everywhere by habit. A directed mode is a true
bound for every operation, the faithful functions included: `Floor` never
returns a value above the true result (`docs/math/functions.md`). With a
directed conversion the round trip needs one more bit (step 3).

## 6. Decide what an overflow means

| Situation                                                | Use           |
| -------------------------------------------------------- | ------------- |
| An out-of-range result is a fault the caller handles     | `checked_`    |
| The quantity has a physical limit and clamping models it | `saturating_` |

- Propagate a `None` with `?` or handle it with `let Some(x) = ... else`. Never
  `unwrap` or `expect` a computed value: that puts back the panic the crate
  removed.
- A constant may be built with `match ... { Some(v) => v, None => panic!() }` in
  a `const`: it fails when the program is compiled, never when it runs.
- `saturating_` records nothing. Use it only where the clamped value is a
  correct thing to act on.
- A division by zero is `None` in both families.

## Signals and filters

```rust
use safenum::{Dec32, Fx32, Linear, LowPass, Rounding, Signal, SignalDef};

const MODE: Rounding = Rounding::NearestTiesEven;

// Engine speed: 0.25 rpm per bit; 0xFFFF "not available", 0xFFFE "error".
const SPEED: SignalDef<2> = SignalDef {
    coding: match Linear::new(Dec32::from_raw(25), Dec32::ZERO) {
        Some(coding) => coding,
        None => panic!(),
    },
    raw_min: 0,
    raw_max: 64_255,
    not_available: Some(0xFFFF),
    error: Some(0xFFFE),
};

fn smooth(filter: &mut LowPass<16>, raw: i64) -> Option<Dec32<2>> {
    // An invalid frame leaves the filter as it is.
    if let Signal::Valid(speed) = SPEED.decode(raw) {
        let sample: Fx32<16> = speed.checked_to_fx(MODE)?;
        filter.update(sample);
    }
    filter.value().checked_to_dec(MODE)
}

let Some(start) = Fx32::<16>::checked_from_int(800) else {
    return;
};
let Some(mut filter) = LowPass::new(2, start, MODE) else {
    return;
};
assert_eq!(smooth(&mut filter, 3204), Some(Dec32::from_raw(80_025)));
assert_eq!(smooth(&mut filter, 0xFFFF), Some(Dec32::from_raw(80_025)));
```

- `SignalDef::decode` tests the reserved codes first, then the range. Match on
  `Signal`; do not invent a default for an invalid frame.
- The three filters keep their state exactly, so no error builds up from sample
  to sample; the only rounding is the one that produces an output
  (`docs/math/filters.md`).
- `LowPass::new(shift, initial, mode)` has the coefficient `2^-shift`;
  `MovingAverage<F, N>` rounds when read; `Integrator` clamps between two bounds
  and says so with `is_saturated`.

## Precision against cost

`reference/operations.md` gives, for each operation, its guarantee and the
instructions it executes on a 32-bit processor without a floating-point unit.
The rules that follow from it:

- **Sums, comparisons and binary products are cheap**: a few instructions. Use
  binary inside a loop.
- **A division by a run-time value costs about ten products**, in either base.
  Divide by a constant, or multiply by a reciprocal computed once outside the
  loop, when the added rounding fits the budget.
- **A crossing between decimal and binary is cheap one way and dearer the
  other**: binary to decimal is a product, decimal to binary a division by a
  constant. Cross at the edges, not in the loop.
- **Square root, exponential, logarithm, sine**: hundreds of instructions.
  **Powers and `atan2`**: over a thousand. Hoist them out of loops; prefer
  `checked_powi` to `checked_pow` for an integer exponent; prefer a table with
  `checked_interp` when a bounded error on a known interval is enough.
- **64 bits cost several times 32 bits**, and a 64-bit decimal product or
  quotient much more. Use them when the range and the round trip cannot both
  hold in 32 bits, not for comfort.
- **More fractional bits cost nothing** within a width: take the margin.

## Before you finish

Read `reference/review.md` and check the code against it.
