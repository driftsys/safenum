# serde (feature `serde`)

Compiled only with the `serde` feature, which is off by default. Without it the
crate has no dependency. With it, the crate depends on
[`serde`](https://serde.rs) built without its `std` and `alloc` features, and
the four numeric types implement `Serialize` and `Deserialize`.

```toml
[dependencies]
safenum = { version = "0.2", features = ["serde"] }
```

## What a format receives

| Type       | Human-readable format (JSON, TOML, YAML)       | Other format (Postcard, bincode) |
| ---------- | ---------------------------------------------- | -------------------------------- |
| `Dec32<D>` | the exact decimal text, as a string: `"12.34"` | the raw integer, as an `i32`     |
| `Dec64<D>` | the exact decimal text, as a string            | the raw integer, as an `i64`     |
| `Fx32<F>`  | the raw integer, as an `i32`                   | the raw integer, as an `i32`     |
| `Fx64<F>`  | the raw integer, as an `i64`                   | the raw integer, as an `i64`     |

A format says which kind it is through `is_human_readable`.

- **A decimal value is its text** where a person reads the data: the text of
  `Display`, which `parse` reads back exactly. Nothing is rounded in either
  direction.
- **A binary value is its raw integer everywhere.** Its decimal text would be a
  rounding, and a rounding takes a mode that a data format cannot carry. A
  configuration file that should hold `0.1` for an `Fx32` holds it as a `Dec32`,
  or as text read with `Fx32::parse(text, mode)`, where the mode is written in
  the program.
- **The format parameter is not written.** `D` and `F` are part of the type, as
  for the raw integer of `from_raw`: the reader states them, and a raw integer
  read with another `F` is another value.

## Reading

- **A decimal from a human-readable format** is read from a string, with
  `parse`. A text it refuses is a deserialisation error whose message starts
  with the reason of `ParseDecError`: `invalid decimal syntax`,
  `more fractional digits than the format holds`, or `decimal out of range`.
- **A decimal is not read from a number.** `12.34` without quotes is refused
  (`invalid type: floating point ..., expected a decimal number with at most 2
  fractional digits, as text`):
  a format reads such a number through a float, which is not the decimal that
  was written. An integer without quotes is refused too.
- **A raw integer** that does not fit the width of the type is refused by
  serde's reader of `i32` or `i64`; it is never wrapped. A text or a fraction
  where the raw integer is expected is refused.
- Every refusal is an `Err` of the format. Nothing panics.

## No allocation

The text is written through `Serializer::collect_str`, which hands the format
the `Display` of the value, and read from the `&str` the format hands to the
visitor: the crate holds no buffer and allocates nothing. With
`default-features = false` on serde the build needs neither `std` nor `alloc`;
`just no-std` builds it so for the bare-metal targets.

```rust,ignore
use safenum::{Dec32, Fx32};

let limit = Dec32::<1>::from_raw(1305);
assert_eq!(serde_json::to_string(&limit).unwrap(), "\"130.5\"");
assert_eq!(serde_json::from_str::<Dec32<1>>("\"130.5\"").unwrap(), limit);

let gain = Fx32::<16>::from_raw(6554);
assert_eq!(serde_json::to_string(&gain).unwrap(), "6554");
```

The example is not compiled with the book: it needs the feature and a format.
`tests/serde.rs` runs the same lines.

## Checked by

- Unit tests in `src/serde.rs`, through the minimal format of
  `tests/common/wire.rs`, which records what a type hands to a format:
  `a_decimal_is_text_when_readable_and_raw_otherwise`,
  `a_binary_value_is_raw_in_both`, `a_decimal_is_read_from_its_form_only`,
  `a_binary_value_is_read_from_its_raw_integer`,
  `a_refused_text_carries_its_reason`, `a_wrong_type_names_what_was_expected`.
- `tests/serde.rs`, against JSON (`serde_json`) and Postcard (`postcard`):
  hand-computed texts and bytes (`decimal_is_its_text_in_json`,
  `decimal_is_its_raw_integer_in_postcard`, `binary_is_its_raw_integer_in_both`,
  `extremes_survive`, `a_refused_text_is_an_error_with_its_reason`,
  `a_decimal_is_not_read_from_a_number`,
  `a_binary_value_is_read_from_its_integer_only`, `inside_a_struct`); the oracle
  `formats_*` (random values of the four types survive both formats, the JSON of
  a decimal is its `Display` text in quotes, Postcard holds the raw integer, and
  any text gives the value or the reason of `parse`); the grid `grid_serde`
  (every `D` and every `F` of the four types, on the edges of the range); the
  exhaustive `every_small_value_survives` (every 16-bit raw value, both kinds of
  format).
- Kani harnesses `serde_raw_round_trip` (every `i32`: the raw-integer form of
  `Fx32<16>` and `Dec32<2>` is written and read back, an `i64` is accepted
  exactly when it fits) and `serde_raw_round_trip_wide` (every `i64`, for
  `Fx64<32>` and `Dec64<4>`).
- Limit: the text form is not proved by Kani, which would have to run the
  formatting machinery of `core`. It rests on the tests above and on the
  harnesses of `parse`.
- `just no-panic` calls the four types through the minimal format, in both
  kinds, written and read, from each form including the ones they refuse. Limit:
  it does so with an error type that drops serde's message unformatted. A format
  that prints the message links the float formatting of `core`, because serde's
  message can name a float; that code holds panic paths of its own, which no
  input of this crate reaches.
