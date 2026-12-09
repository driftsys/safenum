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

## Trigonometry

On both types, with `S` the scale of the format and angles in radians:

| Function                 | Result                                                                                                         | Fails                                                                          |
| ------------------------ | -------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------ |
| `sin(mode)`, `cos(mode)` | `sin(x) * S` and `cos(x) * S`, faithful (error bound `2^-45` of a step)                                        | never                                                                          |
| `checked_atan2(x, mode)` | the angle of the point `(x, y)` for the receiver `y`, in `(-pi, pi]`, faithful (error bound `2^-59` of a step) | `None` at the origin, or if the angle does not fit (`Fx64<62>` from 2 radians) |
| `atan(mode)`             | the angle of the point `(1, x)`, faithful, same bound                                                          | never                                                                          |

- **The sine and the cosine** are faithful, as on 32 bits: a nearest mode is
  within `1/2 + 2^-45` of a step of the true value; `Floor` is never above it
  and `Ceil` never below it, within `1 + 2^-44` of a step; `Trunc` is `Floor`
  for a positive result and `Ceil` for a negative one. The precise bound is
  `2^-108 * S + 2^-61` of a step in place of `2^-45`. `sin 0` and `cos 0` are
  exact, the result is never above one in magnitude nor of the wrong sign, and
  the sine is never above its argument in magnitude. The argument is reduced
  with `2 / pi` on 192 bits: the bound holds over the whole range.
  [The 64-bit sine and cosine](../math/wide-trig.md) derives the bound.

- **The arctangent** is faithful: a nearest mode is within `1/2 + 2^-59` of a
  step, a directed mode on its side within `1 + 2^-58`. The precise bound is
  `2^-122 * S + 2^-61`. The angle of a point of the positive `x` axis is zero in
  every mode; the result has the sign of `y`, depends on the quotient and the
  quadrant only, and `atan` is never above its argument in magnitude.
  [The 64-bit arctangent](../math/wide-atan.md) derives the bound and gives the
  one known case where a nearest mode takes the further neighbour.

- **A value that fits 32 bits** gives, through the 64-bit type of the same
  format, the result of the 32-bit function or its neighbour: both are faithful
  and each kernel has its own bound, so the two may differ by one step where the
  true result is beside a representable value or a half step.

- **Cost**: about forty 64-bit multiplications for a sine or a cosine and no
  division; about fifty and four divisions of 128 bits through one reciprocal
  for an arctangent, at the instruction counts of [Cost](../guide/cost.md).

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

## Not provided

Mixed-format products and quotients, the reciprocal, the decimal text of a
binary value (`display`), the square root, the exponentials, the logarithms, the
powers and interpolation exist for the 32-bit types only.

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
- `sin`, `cos`: harnesses `trig64_reduce_total`, `trig64_series_total`,
  `trig64_zero`, `trig64_small_total`; unit tests `trig_known_values` and those
  of `src/trig64.rs` (the constants recomputed by the reference, the closest
  approach to a multiple of `pi / 2` in every format, the measured error of the
  kernel asserted against its bound, the rounding table with one column per
  mode); oracle tests `trig64_*` and `trig64_narrow_*`; grid test `grid_trig64`;
  exhaustive test `trig64_small_arguments`.
- `checked_atan2`, `atan`: harnesses `atan64_fixed_cases`,
  `atan64_first_octant_total`, `atan64_interval_small`; unit tests
  `atan_known_values` and those of `src/atan64.rs` (the tables recomputed by the
  reference, the measured error of the kernel asserted against its derived
  bound, the rounding table with one column per mode); oracle tests `atan64_*`
  and `trig64_narrow_*`; grid test `grid_atan64`; exhaustive test
  `atan2_64_small_arguments`.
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
