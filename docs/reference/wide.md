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

| Function                                | Result                                                                                          |
| --------------------------------------- | ----------------------------------------------------------------------------------------------- |
| `Display`                               | sign, integer part, and for `D > 0` a point and exactly `D` digits; formatter flags are ignored |
| `parse(text)` (a `const fn`), `FromStr` | the grammar and the errors of `Dec32::parse`; exact, nothing is rounded                         |
| `checked_to_fx::<F>(mode)`              | `fit(round(raw * 2^F / 10^D, mode))`                                                            |
| `saturating_to_fx::<F>(mode)`           | `sat(round(raw * 2^F / 10^D, mode))`                                                            |
| `checked_to_dec32()`                    | the same value as a `Dec32<D>`; `None` if the raw integer leaves `i32`; needs `D <= 9`          |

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

## Interpolation

On both types, with the contract of the 32-bit functions
([Linear interpolation](../math/interpolation.md)):

| Function                         | Result                                                                                | Fails                                                         |
| -------------------------------- | ------------------------------------------------------------------------------------- | ------------------------------------------------------------- |
| `checked_lerp(to, t, mode)`      | `round(a + (b - a) * t / S_T, mode)`, `t` a value of the same type with its own scale | `None` if `t` is outside `[0, 1]`                             |
| `checked_interp(&xs, &ys, mode)` | piecewise-linear table value at `self`, rounded once                                  | `None` outside the table, or for an empty or mismatched table |

- The result is the exact interpolated value rounded once
  ([W10](../math/wide.md#interpolation)). It lies between the two ends, or
  between the two values of the segment, so it always fits, whatever the
  distance between them.
- `xs` must be strictly increasing; a table that is not cannot cause a panic, as
  on 32 bits. The values `ys` have their own format.
- A value that fits 32 bits gives the same result as the 32-bit function.
- **Cost**: `Fx64::checked_lerp` shifts a 128-bit product. `Dec64::checked_lerp`
  divides it by a constant, with a reciprocal prepared at compile time.
  `checked_interp` divides it by the length of the segment, with a reciprocal
  computed when the program runs, after a bisection of the table.

## Not provided

Mixed-format products and quotients, the reciprocal, the decimal text of a
binary value (`display`) and the mathematical functions exist for the 32-bit
types only.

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
  and `rescale` for the decimal, `between_32_and_64_bits`, `display`,
  `parse_grammar`, `parse_reads_back_display`).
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
- `checked_lerp`, `checked_interp`: harnesses `wide_interp_round_spec_8` (the
  kernel against the definition of each mode: 8-bit ends, denominators up to 8),
  `wide_interp_round_full_slope` (from one end of the range to the other),
  `fx64_lerp_total` (every `i64` triple: no panic, `None` exactly outside the
  interval, result between the ends), `dec64_lerp_small` (16-bit ends, every
  `i64` weight), `interp64_total` (every table of up to four 8-bit entries,
  sorted or not: no panic, no out-of-bounds access); unit tests
  `interp_round_run_table` and `interp_product_reaches_the_top`
  (`src/int128.rs`), `lerp_known_values`, `interp_known_values`,
  `lerp_beyond_32_bits`, `interp_beyond_32_bits` (`src/fx64.rs`,
  `src/dec64.rs`); oracle tests `lerp64_*` (six format combinations per type,
  with `same_as_32_bits`), `fx64_interp`, `dec64_interp`,
  `interp64_never_panics`, `interp64_same_as_32_bits`; grid tests `grid_lerp64`
  (every weight format of both types) and `grid_interp64`; exhaustive tests
  `lerp64_small_windows` and `interp64_small_tables`.
