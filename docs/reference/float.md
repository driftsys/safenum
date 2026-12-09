# Floating point (feature `float`)

Compiled only with the `float` feature, which is off by default. Without it the
crate names no floating-point type.

A float is read as the exact number its bits stand for, and written from its
bits. No floating-point operation runs: the conversions need no floating-point
unit and no soft-float library, and they are `const fn`.

## From a float

`fn Fx32::<F>::checked_from_f64(x: f64, mode: Rounding) -> Option<Fx32<F>>`

`fn Fx32::<F>::checked_from_f32(x: f32, mode: Rounding) -> Option<Fx32<F>>`

`fn Dec32::<D>::checked_from_f64(x: f64, mode: Rounding) -> Option<Dec32<D>>`

`fn Dec32::<D>::checked_from_f32(x: f32, mode: Rounding) -> Option<Dec32<D>>`

- **Domain**: any bits. A NaN and an infinity give `None`.
- **Result**: `fit(round(x * 2^F, mode))` for `Fx32<F>` and
  `fit(round(x * 10^D, mode))` for `Dec32<D>`, where `x` is the exact value of
  the float. The range is tested after the rounding: `2147483647.5` fits
  `Fx32<0>` with `Floor` and not with `Ceil`.
- **Zero**: both zeros give 0. A subnormal is a number like any other.
- **Error**: that of one rounding to the format, as for the conversions between
  the types: less than one unit for a directed mode, at most half for a nearest
  mode.
- **What the float holds is seldom the decimal that was written.** `0.285` is
  stored a little below 0.285, so to two places it rounds to 0.28 in every
  nearest mode. The conversion rounds the stored number, once, and does not
  guess the literal.
- **Intermediates**: the significand, below `2^53`, times `10^D <= 10^9` is
  exact on 83 bits; only the shift by the exponent rounds, in `i128`.

## To a float

`fn Fx32::<F>::to_f64(self) -> f64`

`fn Fx32::<F>::to_f32(self, mode: Rounding) -> f32`

`fn Dec32::<D>::to_f64(self, mode: Rounding) -> f64`

`fn Dec32::<D>::to_f32(self, mode: Rounding) -> f32`

- **Domain**: any value. The result is finite and normal, or the positive zero
  for 0: the magnitudes of both types lie between `2^-30` and `2^31`.
- **Result**: the float that `mode` selects among the two around the exact
  value, with the usual reading of the modes on the number line; a tie is the
  midpoint of two neighbouring floats, and `NearestTiesEven` takes the one whose
  last significand bit is zero.

| Conversion            | Exact                                                          |
| --------------------- | -------------------------------------------------------------- |
| `Fx32<F>` to `f64`    | always: 31 bits in a significand of 53, hence no `mode`        |
| `Fx32<F>` to `f32`    | when the raw integer, without its trailing zeros, fits 24 bits |
| `Dec32<D>` to a float | when the value is a binary fraction that the significand holds |

- **One rounding.** `Dec32<D>` to `f32` rounds the exact quotient once; it does
  not pass through an `f64`.
- **The literal.** `Dec32<D>::to_f64(NearestTiesEven)` is the `f64` that the
  decimal literal of the value denotes: `12.34` gives `12.34_f64`.
- **Monotonic** in the value, for each mode.
- **Intermediates**: `|raw| * 2^96 <= 2^127` divided by `10^D` with the
  reciprocal kernel, the remainder kept as a sticky bit.

## Round trip

- `Fx32<F>` to `f64` and back returns the starting value in every mode, since
  the way there is exact.
- `Dec32<D>` to `f64` in any mode and back in a nearest mode returns the
  starting value: the float is within `2^-22` of a unit of the decimal.
- Through an `f32` neither holds in general: 24 bits do not hold an `i32`.

## Checked by

- Harnesses `fx24_from_f64_total`, `fx24_from_f32_total` and
  `dec2_from_f64_total` (no panic for any bits and any mode; `None` for a NaN,
  an infinity and a value beyond the range, `Some` inside it),
  `fx24_from_f64_value` (inside the range, `Floor` and `Ceil` bracket the float
  scaled by `2^24` and every mode gives one of the two), `fx24_f64_round_trip`
  (every value, every mode), `fx0_to_f32_is_the_cast` (the nearest-even result
  is the processor's conversion of the integer, the directed modes bracket it,
  and `to_f64` is exact), `dec2_to_f64_small` (16-bit values: finite, of the
  sign of the value, `Floor` at most `Ceil`).
- Unit tests in `src/float.rs`: `decode_reads_the_three_fields`,
  `fx_to_f32_rounds_in_each_mode`, `fx_to_float_is_exact_where_it_fits`,
  `dec_to_float_rounds_in_each_mode`,
  `dec_to_float_is_exact_for_a_binary_fraction`,
  `from_float_rounds_in_each_mode`, `from_float_tests_the_range_after_rounding`,
  `from_float_refuses_what_is_not_a_number_in_range`,
  `from_float_rounds_the_smallest_values`,
  `a_value_survives_the_trip_through_an_f64`.
- Oracle tests
  `float::*::{dec_to_float, fx_to_float, dec_from_float,
  fx_from_float, round_trip}`
  (four `D`/`F` pairs): each result is checked on integers against the
  definition of its mode, from the two floats that bracket the exact value;
  where one operation of the processor is correctly rounded (a division of two
  exact floats, a conversion of an exact `f64` to `f32`), the result is also
  compared with it.
- Grid tests `grid_dec_float` (every `D`) and `grid_fx_float` (every `F`): the
  same checks on the grid, with the floats around each grid value and around
  each midpoint, the special values, and monotonicity.
- Link check `just no-panic`: with the feature on, the program that calls these
  operations links for a soft-float target without any routine of the
  floating-point library, and without a panic path.
