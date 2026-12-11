# defmt (feature `defmt`)

Compiled only with the `defmt` feature, which is off by default. Without it the
crate has no dependency. With it, the crate depends on
[`defmt`](https://defmt.ferrous-systems.com), and the numeric types, `Signal`,
`Rounding` and `ParseDecError` implement `defmt::Format`.

```toml
[dependencies]
safenum = { version = "0.2", features = ["defmt"] }
```

On a microcontroller `core::fmt` costs code size, and the logs go through
`defmt`: the target sends the index of a format string and the arguments, and
the host writes the line. No implementation here uses `core::fmt`.

## What is logged

| Type            | The log line shows                                    | The target sends                             |
| --------------- | ----------------------------------------------------- | -------------------------------------------- |
| `Dec32<D>`      | the exact decimal text: `12.34`                       | the text, at most 12 bytes                   |
| `Dec64<D>`      | the exact decimal text                                | the text, at most 21 bytes                   |
| `Fx32<F>`       | `Fx32<24>(raw 8388608)`                               | `F` as a `u32` and the raw integer, 8 bytes  |
| `Fx64<F>`       | `Fx64<32>(raw 6442450944)`                            | `F` as a `u32` and the raw integer, 12 bytes |
| `FxDisplay<N>`  | the rounded decimal text: `0.3333`                    | the text, at most 21 bytes                   |
| `Rounding`      | the name of the mode: `NearestTiesEven`               | nothing but the format string                |
| `ParseDecError` | the name of the reason: `TooManyDigits`               | nothing but the format string                |
| `Signal<T>`     | `Valid(12.34)`, `NotAvailable`, `Error`, `OutOfRange` | for `Valid`, what the value sends            |

Every frame starts with the index of its format string, two bytes; a text is
sent with its length, four bytes.

- **A decimal value logs its exact text**, the one `Display` writes and
  `checked_text` puts in a buffer: the sign, the integer digits, a point and
  exactly `D` digits. It is written into a buffer on the stack, of the length of
  the longest text, by [`checked_text`](dec.md), and sent as a string. Nothing
  is rounded.
- **A binary value logs its raw integer with its format.** Its decimal text
  would be a rounding, and a rounding takes a mode. The raw integer is exact,
  and the line states `F`, without which it has no value.
- **To log a binary value in decimal, log its `display`**: `FxDisplay` is the
  text rounded to a stated number of digits with a stated mode, and it
  implements `Format` too.
- **`Signal<T>` logs its value** when it has one, as `T` logs itself, for any
  `T` that implements `Format`.

```rust,ignore
use safenum::{Dec32, Fx32, Rounding};

let speed = Dec32::<1>::from_raw(1305);
let gain = Fx32::<16>::from_raw(21845);
defmt::info!("speed {} km/h", speed); // speed 130.5 km/h
defmt::info!("gain {}", gain); // gain Fx32<16>(raw 21845)
defmt::info!("gain {}", gain.display::<4>(Rounding::NearestTiesEven)); // gain 0.3333
```

## Display hints

A display hint of the log macro (`{:x}`, `{:?}`) applies to the integers of a
frame. A decimal value is sent as a string and ignores it; the raw integer of a
binary value follows it, so `{:x}` shows it in hexadecimal.

## Tested by

- Unit tests in `src/defmt.rs`: the text handed to the logger, and its two
  fallbacks.
- `tests/defmt.rs`, with the `unstable-test` feature of `defmt`, which gives the
  bytes of a frame to the test: hand-computed frames of each type, with one
  column per rounding mode for `FxDisplay`; `grid_defmt`, every `D` of both
  decimal types and every number of digits of `FxDisplay` on edge values,
  against a text built digit by digit; property tests against `Display`.
- Kani: `defmt_text_total`, the text of a `Dec32` in its buffer
  ([proofs](../guide/proofs.md)). The 21-byte buffer of the two other types has
  no harness of its own.
- `checks/no-panic` links every implementation without a panic path, and
  `checks/no-fmt` without `core::fmt`.

**Not tested: the format strings.** The words of a line (`Fx32<`, `raw`, the
names of the variants) are in the symbol table of the firmware and are joined to
the frame by the host. A test on the host reads the frame only; the strings are
checked by reading `src/defmt.rs`.
