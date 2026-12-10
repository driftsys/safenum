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

## Exponentials and logarithms

On both types, with `S` the scale of the format:

| Function              | Result                                                                | Fails                                                              |
| --------------------- | --------------------------------------------------------------------- | ------------------------------------------------------------------ |
| `checked_exp(mode)`   | `e^x * S`, faithful (error bound `2^-34` of a step)                   | `None` if the result does not fit                                  |
| `checked_exp2(mode)`  | `2^x * S`, faithful; exact power rounded once for an integer `x`      | `None` if the result does not fit                                  |
| `checked_exp10(mode)` | `10^x * S`, faithful; exact for an integer `x` whose power is a value | `None` if the result does not fit                                  |
| `checked_ln(mode)`    | `ln(x) * S`, faithful (error bound `2^-37` of a step)                 | `None` for zero or a negative value, or if the result does not fit |
| `checked_log2(mode)`  | `log2(x) * S`, faithful; exact for a power of two                     | `None` for zero or a negative value, or if the result does not fit |
| `checked_log10(mode)` | `log10(x) * S`, faithful; exact for a power of ten                    | `None` for zero or a negative value, or if the result does not fit |

- **The exponentials** are faithful, not correctly rounded, as on 32 bits: a
  nearest mode is within `1/2 + 2^-34` of a step of the true value; `Floor` and
  `Trunc` never exceed it and `Ceil` is never below it, within `1 + 2^-33` of a
  step. The precise bound is the smaller of `2^-34` and `2^-97` of the result in
  steps. A directed mode may therefore return the next value outward when the
  true value is within `2^-33` of a step of a representable one: in the finest
  formats this happens for the arguments nearest to zero, which
  [The 64-bit exponentials](../math/wide-exp.md) lists. A very negative argument
  gives zero, or one step under `Ceil`. The exact points (`e^0`, the
  representable integer powers of two and of ten) are exact in every mode.

- **The logarithms** are faithful: a nearest mode is within `1/2 + 2^-37` of a
  step of the true value; `Floor` is never above it and `Ceil` never below it,
  within `1 + 2^-36` of a step; `Trunc` is `Floor` for a positive result and
  `Ceil` for a negative one, and never of the opposite sign. The precise bound
  is `2^-99 * S` of a step in place of `2^-37`. `ln 1`, `log2` of a power of two
  and `log10` of a power of ten are exact in every mode. Beside one, in the
  finest formats, a directed mode steps outward for the arguments that
  [The 64-bit logarithms](../math/wide-log.md) lists.

- **Cost**: no division. The kernels work on two 64-bit limbs: about fifty
  64-bit multiplications for an exponential and forty for a logarithm, at the
  instruction counts of [Cost](../guide/cost.md).

## Powers

On both types:

| Function                 | Result                                                                                                                                             | Fails                                                                                                              |
| ------------------------ | -------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------ |
| `checked_powi(n, mode)`  | `x^n` for an integer `n`; exact when the result is a small fraction, faithful otherwise                                                            | `None` if the result does not fit, and for zero to a negative power                                                |
| `checked_pow(exp, mode)` | `x^y` for an exponent of the same format; an integer exponent gives `checked_powi`; exact for a rational result of small terms, faithful otherwise | `None` if the result does not fit, for zero to a negative power, and for a negative `x` with a fractional exponent |

- **`checked_powi`** computes `x^n` for an integer `n` of either sign. `x^0` is
  one, for zero too; `x^1` is `x`. With `x = p / q` in lowest terms, the result
  is the exact value rounded once, in every mode, when `p^|n|` and `q^|n|` are
  below `2^63`, when `n` is 2 (a square is `checked_mul` of the value by
  itself), and whenever the exact result is a value of the format or halfway
  between two. Elsewhere it is faithful, with the bound of the exponentials
  above: the smaller of `2^-34` of a step and `2^-97` of the result. A directed
  mode can then return the next value outward: for a cube or a higher power of a
  value beside one, in the finest formats (`F >= 50`, `D >= 15`), `Floor` and
  `Trunc` do. [The 64-bit powers](../math/wide-pow.md) has the derivation and
  the list.
- **`checked_pow`** computes `x^y` for an exponent of the same format. An
  exponent that is an integer gives the result of `checked_powi`. Otherwise zero
  to a positive power is zero, and a negative `x` gives `None`. With the
  exponent `n / b` in lowest terms, the result is rational only when
  `x = (s /
  t)^b`; it is then `(s / t)^n`, exact under the rule of
  `checked_powi`. Everything else is faithful, with the same bound.
- **Against the 32-bit powers**: on a value and an exponent that fit 32 bits,
  the result is the same wherever the 32-bit power is a fixed case or correctly
  rounded, and at most one step away elsewhere.
- **Cost**: two 64-bit divisions to reduce the argument; then either a few
  64-bit products and one 128-bit rounded division, or about sixty 64-bit
  multiplications. A fractional exponent adds two root searches. See
  [Cost](../guide/cost.md).

## Not provided

Mixed-format products and quotients, the reciprocal, the decimal text of a
binary value (`display`), the square root, the trigonometric functions and
interpolation exist for the 32-bit types only.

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
- `checked_exp`, `checked_exp2`, `checked_exp10`: harnesses
  `exp64_exact_points`, `exp64_reduce_total`, `exp64_kernel_total`,
  `exp64_round_total`, `wide_mul_high_small_limbs`; unit tests
  `exp_known_values`, `exp_exact_points_and_ends` and those of `src/exp64.rs`
  (the constants recomputed by the reference, the measured error of the kernel
  asserted against its bound, the rounding table with one column per mode);
  oracle tests `exp64_*`; grid test `grid_exp64`; exhaustive test
  `exp64_small_formats`.
- `checked_ln`, `checked_log2`, `checked_log10`: harnesses `log64_exact_points`,
  `log64_of_non_positive_is_none`, `log64_kernel_total`, `log64_round_total`;
  unit tests `log_known_values`, `log_exact_points_and_ends` and those of
  `src/log64.rs`; oracle tests `log64_*`; grid test `grid_log64`; exhaustive
  test `log64_small_arguments`.
- `checked_powi`, `checked_pow`: harnesses `powi64_trivial`,
  `powi64_square_is_the_product`, `pow64_of_zero`, `pow64_of_zero_dec`,
  `pow64_exponent_total`, `pow64_log_total`, `pow64_log_total_dec`,
  `pow64_wide_power_small`, `pow64_times_small_limbs`, `pow64_root_small`; unit
  tests `powi_known_values`, `pow_known_values` and those of `src/pow64.rs` (the
  constants recomputed by the reference, the measured error of the logarithm
  asserted against its bound, the exact path and the directed modes beside one
  with one column per mode), `magnitude_of_the_lowest_value` in `src/exp64.rs`;
  oracle tests `powi64_*` and `pow64_*` (with `square_is_the_product` and
  `integer_exponent`), and `pow64_narrow_*` against the 32-bit powers; grid
  tests `grid_powi64` and `grid_pow64`; exhaustive tests
  `powi64_small_arguments` and `pow64_small_arguments`.
- Against the 32-bit functions: oracle tests `explog64_narrow_*` (a value that
  fits 32 bits, in four formats of each type: the two results are at most one
  step apart, since both are faithful to the same value and neither is correctly
  rounded; where the 32-bit result leaves its range the 64-bit one is at that
  end or beyond).
