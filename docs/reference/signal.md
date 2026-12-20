# Signals

`Linear<D>`, `Signal<T>` and `SignalDef<D>`: the linear coding between a raw
integer and a `Dec32<D>`, and the validity of a received value. The mathematics
is in [Signals: factor and offset](../math/signals.md).

## Linear\<D\>

`value = raw * factor + offset`, with `factor` and `offset` two `Dec32<D>`.

| Function               | Result                                                | Fails                                |
| ---------------------- | ----------------------------------------------------- | ------------------------------------ |
| `new(factor, offset)`  | the coding                                            | `None` for a zero factor             |
| `factor()`, `offset()` | the two parameters                                    | never                                |
| `checked_decode(raw)`  | `raw * factor + offset`, exact, for `raw: i64`        | `None` if it does not fit `Dec32<D>` |
| `encode(value, mode)`  | `round((value - offset) / factor, mode)`, as an `i64` | never                                |

- **`checked_decode`** has no rounding. The product and the sum are checked in
  `i64`; when either leaves it the value is beyond the range by at least `2^62`.
- **`encode`** rounds the quotient once. `|value - offset| < 2^32` is exact in
  `i64`; the result is below `2^32` in magnitude. For a negative factor both
  terms are negated and the same rational is divided by a positive integer. The
  mode applies to the quotient: with a negative factor, `Floor` gives a value
  that is not below `value`.
- **Round trip**: `encode(checked_decode(raw)?, mode) == raw` for every mode.
  The decoded value of `encode(value, mode)` differs from `value` by less than
  `|factor|` (directed modes) or at most `|factor| / 2` (nearest modes).
- **Cost**: one multiplication and one addition to decode; one 64-bit division
  to encode.

## Signal\<T\>

`Valid(T)`, `NotAvailable`, `Error`, `OutOfRange`. `valid()` gives `Option<T>`,
`is_valid()` a `bool`.

`Debug` of a signal, of a coding and of a description shows the values in the
form of [`Dec32`](dec.md): `Valid(Dec32<2>(90.00))`,
`Linear { factor: Dec32<2>(0.75), offset: Dec32<2>(-48.00) }`.

`Display`, for a `T` that has it, writes one text per state:

| State          | Text                                              |
| -------------- | ------------------------------------------------- |
| `Valid(value)` | the text of `value`, written by its own `Display` |
| `NotAvailable` | `not available`                                   |
| `Error`        | `error`                                           |
| `OutOfRange`   | `out of range`                                    |

- **A value** receives the formatter as it is: width, fill, alignment, sign,
  zero padding and precision mean what they mean for `T`.
- **A word** honours the width, the fill and the alignment. Without an alignment
  it is placed to the right, as a number is, so that the words and the values of
  a column line up; a field narrower than the word cuts nothing. The precision,
  `0` and `+` do not apply to a word and are ignored: `{:.2}` does not shorten
  `error` to `er`.
- The three words are part of the interface: a change is announced as a change
  of a result.
- **Cost**: that of writing the value; for a word, one pass over the fill and
  the text. No allocation.

## SignalDef\<D\>

Public fields: `coding: Linear<D>`, `raw_min: i64`, `raw_max: i64`,
`not_available: Option<i64>`, `error: Option<i64>`.

| Function                      | Result                                                                                                                                                                         |
| ----------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `decode(raw)`                 | `NotAvailable` or `Error` for the reserved codes, tested first and in that order; `OutOfRange` outside `raw_min..=raw_max` or when the value does not fit; else `Valid(value)` |
| `checked_encode(value, mode)` | `Some(raw)` when `decode` reads `raw = encode(value, mode)` back as `Valid`: inside the range, not a reserved code, and a value that fits; else `None`                         |

A range with `raw_min > raw_max` accepts nothing.

## Linear64\<D\> and SignalDef64\<D\>

The same coding with `factor` and `offset` two `Dec64<D>`, for values that leave
32 bits. The raw integer stays an `i64` and the answer of `decode` is a
`Signal<Dec64<D>>`. `Debug` shows the values in the form of [`Dec64`](wide.md):
`Valid(Dec64<2>(90.00))`.

| Function                            | Result                                                | Fails                                   |
| ----------------------------------- | ----------------------------------------------------- | --------------------------------------- |
| `Linear64::new(factor, offset)`     | the coding                                            | `None` for a zero factor                |
| `factor()`, `offset()`              | the two parameters                                    | never                                   |
| `checked_decode(raw)`               | `raw * factor + offset`, exact, for `raw: i64`        | `None` if it does not fit `Dec64<D>`    |
| `checked_encode(value, mode)`       | `round((value - offset) / factor, mode)`, as an `i64` | `None` if the quotient leaves the `i64` |
| `SignalDef64::decode(raw)`          | as `SignalDef::decode`                                |                                         |
| `SignalDef64::checked_encode(v, m)` | as `SignalDef::checked_encode`                        |                                         |

- **`checked_decode`** forms the product and the sum in 128 bits, where they are
  exact, and tests the range once.
- **`checked_encode`** is the one change of contract: `|value - offset|` is
  below `2^64`, so the quotient by a factor of one or two steps can leave the
  `i64` range, and the function returns an `Option` where `Linear::encode`
  returns a value. With `|factor| >= 3` steps it is always `Some`.
- **Round trip**: `checked_encode(checked_decode(raw)?, mode) == Some(raw)` for
  every mode.
- **Same answers as on 32 bits** for a coding and a value that fit 32 bits.
- **Cost**: one 64-bit by 64-bit product to decode; a reciprocal and a division
  of 128 bits by 64 to encode, without a software 128-bit division.

## Checked by

- Harnesses `signal_decode_exact` (no panic for every `i64` raw integer; exact
  value for a 32-bit raw integer and a 16-bit factor), `signal_encode_total` (no
  panic, magnitude below `2^32`), `signal_encode_8` (the rounded quotient for
  every 8-bit value, factor and offset, both signs of the factor),
  `signal_round_trip_8` (every 8-bit raw integer, factor and offset),
  `signal_def_total` (any range and codes, every raw integer: the answer of
  `decode` case by case), `signal_def_encode_8` (any range and codes, every
  8-bit value, factor and offset: a value is sent exactly when the raw integer
  reads back as a value). The fill around a word is placed by the function that
  places a number, proved by `display_field_total` (every length, width and
  alignment: it makes the width exactly, on the side asked; the characters
  written are not proved).
- Limit: the value of `encode` for 32-bit operands is a 64-bit division with a
  run-time divisor, established by the tests.
- Unit tests in `src/signal.rs`: `decode_is_exact`, `decode_range`,
  `encode_rounds_the_quotient` (one column per mode, both signs of the factor),
  `encode_extremes`, `encode_inverts_decode`, `def_decodes_codes_then_range`,
  `def_with_an_empty_or_single_range`, `def_with_a_negative_factor`,
  `def_never_sends_what_it_cannot_read`, `def_encodes_values_only`; for the
  text, `display_of_each_state` and `display_passes_the_flags_to_the_value`,
  with `field_places_the_number` in `src/text.rs` for the fill.
- Oracle tests `signal_0`, `signal_2`, `signal_9` (`decode`, `encode`, `def`,
  `def_wide`; `display` against the text of the value and the placing of a
  string by the standard library).
- Grid test `grid_signal` (every `D`, the text included); exhaustive test
  `signal_small_codings`.
- Limit: the harness proves the split of the fill, not the characters written;
  those are established by the tests. The panic-freedom check links the
  `Display` of a signal in every state.
- `Linear64`, `SignalDef64`: harnesses `signal64_decode_exact` (no panic for
  every raw integer and coding; exact value for a 32-bit raw integer and a
  16-bit factor), `signal64_encode_8`, `signal64_round_trip_8`,
  `signal64_def_total` (any range, codes, coding and raw integer),
  `signal64_def_encode_8`. Limit: the value of `checked_encode` beyond 8-bit
  operands, and its absence of panic on full operands, are a division of 128
  bits with a run-time divisor, established by the tests. Unit tests in
  `src/signal64.rs`: `decode_is_exact`, `decode_range`,
  `encode_rounds_the_quotient` (one column per mode, both signs of the factor),
  `encode_extremes` (with the quotients that leave `i64`),
  `encode_inverts_decode`, `def_decodes_codes_then_range`,
  `def_with_an_empty_or_single_range`, `def_with_a_negative_factor`,
  `def_never_sends_what_it_cannot_read`, `def_encodes_values_only`. Oracle tests
  `signal64_dec0`, `_dec2`, `_dec9`, `_dec18` (`decode`, `encode`, `def`,
  `def_wide`) and `signal64_narrow_dec0`, `_dec2`, `_dec9` (the answers of the
  32-bit coding). Grid test `grid_signal64` (every `D`); exhaustive test
  `signal64_small_codings`.
