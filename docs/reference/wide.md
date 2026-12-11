# Dec64 and Fx64

`Dec64<D>` (`value = raw * 10^-D`, `D <= 18`) and `Fx64<F>`
(`value = raw *
2^-F`, `F <= 62`), on an `i64` raw value. The mathematics is in
[The 64-bit types](../math/wide.md). Below, `S` is the scale (`10^D` or `2^F`),
and `fit` and `sat` are taken on the `i64` range.

An out-of-range `D` or `F` is a build error, as for the 32-bit types.

## Both types

| Function                                                | Result                                         | Fails                                  |
| ------------------------------------------------------- | ---------------------------------------------- | -------------------------------------- |
| `from_raw`, `raw`, `ZERO`, `ONE`, `MIN`, `MAX`, `SCALE` | the raw integer and the constants              | never                                  |
| `checked_from_int(i)`                                   | `fit(i * S)`                                   | `None` out of range                    |
| `checked_add`, `checked_sub`                            | exact                                          | `None` on overflow                     |
| `saturating_add`, `saturating_sub`                      | exact, clamped                                 | never                                  |
| `checked_neg`, `checked_abs`                            | exact                                          | `None` for `MIN`                       |
| `checked_mul(b, mode)`                                  | `fit(round(a * b / S, mode))`                  | `None` out of range                    |
| `saturating_mul(b, mode)`                               | `sat(round(a * b / S, mode))`                  | never                                  |
| `checked_div(b, mode)`                                  | `fit(round(a * S / b, mode))`                  | `None` for `b == 0` or out of range    |
| `saturating_div(b, mode)`                               | `sat(round(a * S / b, mode))`                  | `None` for `b == 0` only               |
| `checked_mul_int(k)`                                    | `fit(a * k)`, exact                            | `None` on overflow                     |
| `checked_div_int(k, mode)`                              | `round(a / k, mode)`                           | `None` for `k == 0` and for `MIN / -1` |
| `round_to_int(mode)`                                    | `round(a / S, mode)`, an `i64`                 | never                                  |
| `checked_rescale::<N>(mode)`                            | exact to more digits or bits, rounded to fewer | `None` out of range                    |
| ordering, `Default`, `Hash`                             | those of the raw integer                       |                                        |

- **Products and quotients** form the exact numerator in an `i128` (at most
  `2^126`) and round it once. Error when `Some`: less than one step in a
  directed mode, at most half a step in a nearest mode.
- **Cost**: `Fx64` products shift a 128-bit product. `Dec64` products and both
  quotients use one 128-bit division, a library routine on most processors.
  `checked_div_int` and `round_to_int` stay in 64 bits.

## Dec64 only

| Function                                | Result                                                                                                                                                               |
| --------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `Display`                               | sign, integer part, and for `D > 0` a point and exactly `D` digits; formatter flags are ignored                                                                      |
| `parse(text)` (a `const fn`), `FromStr` | the grammar and the errors of `Dec32::parse`; exact, nothing is rounded                                                                                              |
| `checked_text(&mut buf)` (a `const fn`) | the bytes of the `Display` text at the start of `buf`, without `core::fmt`; `None` if `buf` is too short, never with `TEXT_LEN` bytes (20 for `D = 0`, 21 otherwise) |
| `checked_to_fx::<F>(mode)`              | `fit(round(raw * 2^F / 10^D, mode))`                                                                                                                                 |
| `saturating_to_fx::<F>(mode)`           | `sat(round(raw * 2^F / 10^D, mode))`                                                                                                                                 |
| `checked_to_dec32()`                    | the same value as a `Dec32<D>`; `None` if the raw integer leaves `i32`; needs `D <= 9`                                                                               |

`parse(display(a)) == a` for every value.

## Fx64 only

| Function                       | Result                                                                                  |
| ------------------------------ | --------------------------------------------------------------------------------------- |
| `checked_to_dec::<D>(mode)`    | `fit(round(raw * 10^D / 2^F, mode))`                                                    |
| `saturating_to_dec::<D>(mode)` | `sat(round(raw * 10^D / 2^F, mode))`                                                    |
| `checked_to_fx32()`            | the same value as an `Fx32<F>`; `None` if the raw integer leaves `i32`; needs `F <= 30` |

## On the 32-bit types

`Dec32<D>::to_dec64()` and `Fx32<F>::to_fx64()`: the same value on 64 bits,
exact, never fails.

## Not provided

Mixed-format products and quotients, the reciprocal, the decimal text of a
binary value (`display`), the mathematical functions and interpolation exist for
the 32-bit types only.

## Checked by

- Harnesses `wide_div_round_small` (the 128-bit division kernel: every 8-bit
  dividend, divisors 1 to 15, against the definition of each mode),
  `wide_shr_round_definition` (the shift kernel: every dividend of a magnitude
  up to 2^126 and every shift), `wide_fit_and_sat` (every `i128`),
  `wide_exact_ops_total` (sums, differences, negation, absolute value, widening
  and narrowing against the 128-bit result: every pair of `i64`),
  `wide_scaling_total` (`checked_from_int` and `checked_rescale` against the
  exact multiple, `round_to_int`: every `i64`), `wide_int_factors_total` (no
  panic in the integer factors, and when the product fits: every pair of `i64`),
  `fx64_mul_total` (every pair of `i64`: no panic, and the checked and
  saturating forms agree), `wide_mul_div_small` (products and quotients of both
  types on 8-bit raw values, against the definition), `wide_conversions_small`
  (both conversions on 16-bit raw values), `dec64_parse_total` (every text of up
  to four bytes: no panic, and the value or the error of `Dec32`).
- Limit: the value of a product, a quotient or a conversion on full 64-bit
  operands is not proved, nor the absence of panic of the quotients, of the
  decimal product and of the conversions on such operands: a symbolic 128-bit
  multiplication or division is beyond the solver. It is established by the
  tests below, which reach every format and both ends of the range.
- Unit tests in `src/int128.rs` (`div_round_wide_table` with one column per
  mode, `div_round_wide_extremes`, `shr_round_wide_is_the_division`,
  `fit_and_sat_edges`), `src/fx64.rs` and `src/dec64.rs` (`mul_rounds_once`,
  `div_rounds_once`, `to_dec_rounds_once`, `to_fx_rounds_once` with one column
  per mode; `mul_range`, `div_range` (with the clamped quotient),
  `constants_and_integers`, `sums_are_exact_or_refused`, `integer_factors` and
  `round_to_int_and_rescale` for the binary, `integer_factors_and_round_to_int`
  and `rescale` for the decimal, `between_32_and_64_bits`), and `src/text.rs`
  (`display`, `parse_grammar`, `parse_reads_back_display` for the decimal).
- `Dec64::checked_text`: harness `text_bytes_wide_total` (every magnitude of an
  `i64`, sign, number of digits up to 18 and buffer of up to 22 bytes) and
  `text_bytes_value`, the unit tests of `src/buffer.rs`, oracle tests
  `text_bytes_*::dec64` and `text_bytes_wide_*`, grid test `grid_text_bytes`
  (every `D`), exhaustive test `text_bytes_small_values`, the link check
  `checks/no-fmt/check.sh`. See [`Dec32::checked_text`](dec.md).
- Oracle tests `fx64_*` and `dec64_*` (`mul`, `div`, `sums`, `integers`,
  `rescale`; `text` and `parse` for the decimal), `conv64_*` (`to_fx`, `to_dec`,
  `monotonic`), `roundtrip64_*`, `narrow_and_widen`, against a definition of the
  modes read on the remainder (`is_rounded_quotient_wide`), itself compared with
  the 64-bit definition by `wide_reference_agrees`.
- Grid tests `grid_fx64` (every `F`), `grid_dec64` (every `D`), `grid_conv64`
  (all 1197 pairs of a `D` and an `F`, with the round trip of W4 and the
  exactness of the conversion to decimal for `D >= F`), with a reference that
  computes the rounding where the oracle checks a candidate against the
  definition.
- Exhaustive tests `wide_types_small_values`, `dec64_parses_as_dec32`.
- `compile_fail` doctests: `Fx64::<63>` and `Dec64::<19>` cannot be built;
  `Fx64::<40>` and `Dec64::<12>` cannot be narrowed.
