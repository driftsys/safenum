# Dec64 and Fx64

`Dec64<D>` (`value = raw * 10^-D`, `D <= 18`) and `Fx64<F>`
(`value = raw * 2^-F`, `F <= 62`), on an `i64` raw value. The mathematics is in
[The 64-bit types](../math/wide.md). Below, `S` is the scale (`10^D` or `2^F`),
and `fit` and `sat` are taken on the `i64` range.

An out-of-range `D` or `F` is a build error, as for the 32-bit types.

## Both types

| Function                                                | Result                                                                                          | Fails                                                          |
| ------------------------------------------------------- | ----------------------------------------------------------------------------------------------- | -------------------------------------------------------------- |
| `from_raw`, `raw`, `ZERO`, `ONE`, `MIN`, `MAX`, `SCALE` | the raw integer and the constants                                                               | never                                                          |
| `checked_from_int(i)`                                   | `fit(i * S)`                                                                                    | `None` out of range                                            |
| `saturating_from_int(int)`                              | the same with `sat`                                                                             | never                                                          |
| `checked_sum(&xs)`                                      | `fit(xs[0] + xs[1] + ...)`, exact; zero for an empty slice                                      | `None` if the total does not fit; never for a partial sum      |
| `saturating_sum(&xs)`                                   | `sat` of the same exact total                                                                   | never                                                          |
| `checked_dot(&xs, &ys, mode)`                           | `fit(round((xs[0] * ys[0] + xs[1] * ys[1] + ...) / S, mode))`: one rounding, of the exact total | `None` if the lengths differ or the rounded total does not fit |
| `saturating_dot(&xs, &ys, mode)`                        | the same with `sat`                                                                             | `None` if the lengths differ, only                             |
| `checked_add`, `checked_sub`                            | exact                                                                                           | `None` on overflow                                             |
| `saturating_add`, `saturating_sub`                      | exact, clamped                                                                                  | never                                                          |
| `checked_neg`, `checked_abs`                            | exact                                                                                           | `None` for `MIN`                                               |
| `signum()`, `is_zero()`, `is_negative()`                | the sign as the integer `-1`, `0` or `1`; the two tests                                         | never                                                          |
| `saturating_neg()`, `saturating_abs()`                  | exact, clamped                                                                                  | `MAX` for `MIN`                                                |
| `checked_abs_diff(rhs)`, `saturating_abs_diff(rhs)`     | the exact distance between the two values                                                       | `None`, or `MAX`, if the distance exceeds `MAX`                |
| `midpoint(rhs, mode)`                                   | `round((a + b) / 2, mode)`, without forming the sum                                             | never; the result lies between the operands                    |
| `checked_mul(b, mode)`                                  | `fit(round(a * b / S, mode))`                                                                   | `None` out of range                                            |
| `saturating_mul(b, mode)`                               | `sat(round(a * b / S, mode))`                                                                   | never                                                          |
| `checked_div(b, mode)`                                  | `fit(round(a * S / b, mode))`                                                                   | `None` for `b == 0` or out of range                            |
| `saturating_div(b, mode)`                               | `sat(round(a * S / b, mode))`                                                                   | `None` for `b == 0` only                                       |
| `checked_mul_to::<G, OUT>(b, mode)`                     | `fit(round(a * b * So / (Sa * Sb), mode))`                                                      | `None` out of range                                            |
| `saturating_mul_to::<G, OUT>(b, mode)`                  | the same, clamped                                                                               | never                                                          |
| `checked_div_to::<G, OUT>(b, mode)`                     | `fit(round(a * So * Sb / (b * Sa), mode))`                                                      | `None` for `b == 0` or out of range                            |
| `saturating_div_to::<G, OUT>(b, mode)`                  | the same, clamped                                                                               | `None` for `b == 0` only                                       |
| `checked_sqrt(mode)`                                    | `round(sqrt(a * S), mode)`, correctly rounded                                                   | `None` for a negative value only                               |
| `checked_recip(mode)`                                   | `fit(round(S^2 / a, mode))`                                                                     | `None` for `a == 0` or out of range                            |
| `saturating_recip(mode)`                                | the same with `sat`                                                                             | `None` for zero, only                                          |
| `checked_hypot(b, mode)`                                | `fit(round(sqrt(a^2 + b^2), mode))`                                                             | `None` out of range                                            |
| `saturating_hypot(rhs, mode)`                           | the same, `MAX` where the rounded length does not fit                                           | never                                                          |
| `checked_mul_add(b, c, mode)`                           | `fit(round((a * b + c * S) / S, mode))`: product and sum exact, one rounding, of the sum        | `None` if the rounded sum does not fit                         |
| `saturating_mul_add(b, c, mode)`                        | the same with `sat`                                                                             | never                                                          |
| `checked_mul_int(k)`                                    | `fit(a * k)`, exact                                                                             | `None` on overflow                                             |
| `saturating_mul_int(k)`                                 | the same with `sat`                                                                             | never                                                          |
| `checked_div_int(k, mode)`                              | `round(a / k, mode)`                                                                            | `None` for `k == 0` and for `MIN / -1`                         |
| `saturating_div_int(k, mode)`                           | the same, `MAX` for `MIN / -1`                                                                  | `None` if `k == 0`, only                                       |
| `checked_div_euclid(b)`                                 | the integer `q` of `a = q * b + r`, `0 <= r < abs(b)`, as an `i64`                              | `None` for `b == 0` and for `MIN` by the value of raw `-1`     |
| `saturating_div_euclid(b)`                              | the same, `i64::MAX` for `MIN / -ULP`                                                           | `None` for a zero divisor, only                                |
| `checked_rem_euclid(b)`                                 | that `r`, exact, at the scale of the operands                                                   | `None` for `b == 0`                                            |
| `round_to_int(mode)`                                    | `round(a / S, mode)`, an `i64`                                                                  | never                                                          |
| `fract()`                                               | `a - trunc(a / S) * S`, exact, of the sign of `a`                                               | never                                                          |
| `checked_rescale::<N>(mode)`                            | exact to more digits or bits, rounded to fewer                                                  | `None` out of range                                            |
| `saturating_rescale::<N>(mode)`                         | the same, clamped to the range of the new format                                                | never                                                          |
| ordering, `Default`, `Hash`                             | those of the raw integer                                                                        |                                                                |

`midpoint` is exact when the raw sum is even. When it is odd the mean is half a
raw step from two values, so the error is exactly half a step and `mode` picks
the side: it is a tie, which the three nearest modes settle differently. Cost: a
few instructions, with no multiplication or division. `signum` returns an
integer so that `checked_mul_int` applies it exactly.

- **Products and quotients** form the exact numerator in an `i128` (at most
  `2^126`) and round it once. Error when `Some`: less than one step in a
  directed mode, at most half a step in a nearest mode.
- **Two formats into a third** (`_mul_to`, `_div_to`): `b` has the format `G` (a
  `Dec64<G>` or an `Fx64<G>`) and the result the format `OUT`; `Sa`, `Sb` and
  `So` are the three scales. The exact result is rounded once, whatever the
  formats. A quotient that is out of range by more than the 128-bit working
  holds is refused, or clamped, without a division.
- **Square root, reciprocal, hypotenuse**: correctly rounded, as for the 32-bit
  types. A rounded square root always fits. `checked_hypot` of `MIN` is always
  `None`.
- **Cost**: `Fx64` products shift a 128-bit product. `Dec64` products multiply
  by a reciprocal of the constant `10^k` prepared at compile time, twice when
  `k > 18`. Quotients and the reciprocal divide 128 bits by a reciprocal
  computed at run time, or 64 bits by a library routine when the result has
  fewer bits or digits than the operands. The square root and the hypotenuse run
  one iteration per bit of the root on 128-bit integers, 64 at most.
  `checked_div_int`, `round_to_int` and `fract` stay in 64 bits; the decimal
  `fract` multiplies by the same compile-time reciprocal of `10^D`. See
  [What an operation costs](../guide/cost.md).

## Trigonometry

On both types, with `S` the scale of the format and angles in radians:

| Function                                                              | Result                                                                                                                                         | Fails                                                                               |
| --------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------- |
| `sin(mode)`, `cos(mode)`                                              | `sin(x) * S` and `cos(x) * S`, faithful (error bound `2^-45` of a step)                                                                        | never                                                                               |
| `sin_cos(mode)`                                                       | the pair `(sin, cos)` from one reduction of the angle                                                                                          | never                                                                               |
| `sin_turns(mode)`, `cos_turns(mode)`, `sin_cos_turns(mode)`           | `sin(2 pi x) * S` and `cos(2 pi x) * S` for an angle in turns, and their pair: faithful, and exact at a whole number of quarter turns          | never                                                                               |
| `checked_atan2(x, mode)`                                              | the angle of the point `(x, y)` for the receiver `y`, in `(-pi, pi]`, faithful (error bound `2^-59` of a step)                                 | `None` at the origin, or if the angle does not fit (`Fx64<62>` from 2 radians)      |
| `saturating_atan2(x, mode)` (`Fx64` only: every angle fits a `Dec64`) | the same, `MIN` or `MAX` on the side of the angle where it does not fit                                                                        | `None` when both are zero, only                                                     |
| `atan(mode)`                                                          | the angle of the point `(1, x)`, faithful, same bound                                                                                          | never                                                                               |
| `checked_atan2_turns(x, mode)`, `atan_turns(mode)`                    | the same angles in turns, in `(-1/2, 1/2]`: faithful with the same bound, and the eighths of a turn rounded once on the axes and the diagonals | `None` at the origin only; `atan_turns` never                                       |
| `checked_to_degrees(mode)`, `saturating_to_degrees(mode)`             | `round(raw * 180 / pi, mode)`: radians to degrees, correctly rounded                                                                           | `None`, or the bound, if it does not fit (the result is about 57.3 times the input) |
| `to_radians(mode)`                                                    | `round(raw * pi / 180, mode)`: degrees to radians, correctly rounded                                                                           | never                                                                               |

- **The sine and the cosine** are faithful, as on 32 bits: a nearest mode is
  within `1/2 + 2^-45` of a step of the true value; `Floor` is never above it
  and `Ceil` never below it, within `1 + 2^-44` of a step; `Trunc` is `Floor`
  for a positive result and `Ceil` for a negative one. The precise bound is
  `2^-108 * S + 2^-61` of a step in place of `2^-45`. `sin 0` and `cos 0` are
  exact, the result is never above one in magnitude nor of the wrong sign, and
  the sine is never above its argument in magnitude. The argument is reduced
  with `2 / pi` on 192 bits: the bound holds over the whole range.
  [The 64-bit sine and cosine](../math/wide-trig.md) derives the bound.
- **`sin_cos`** returns the two values of `sin` and `cos` from one reduction.
  **`sin_turns`**, **`cos_turns`** and **`sin_cos_turns`** take the angle in
  turns, reduced exactly: a whole number of turns changes nothing, a whole
  number of quarter turns gives 0, 1 or -1 in every mode, and every other result
  is faithful with the bound of the sine. See
  [the pair, and angles in turns](../math/wide-trig.md#the-pair-and-angles-in-turns).

- **The arctangent** is faithful: a nearest mode is within `1/2 + 2^-59` of a
  step, a directed mode on its side within `1 + 2^-58`. The precise bound is
  `2^-122 * S + 2^-61`. The angle of a point of the positive `x` axis is zero in
  every mode; the result has the sign of `y`, depends on the quotient and the
  quadrant only, and `atan` is never above its argument in magnitude.
  [The 64-bit arctangent](../math/wide-atan.md) derives the bound and gives the
  one known case where a nearest mode takes the further neighbour.
- **`checked_atan2_turns`** and **`atan_turns`** give the angle in turns, in
  `(-1/2, 1/2]`: only the origin gives `None`. On an axis or a diagonal the
  result is the whole number of eighths of a turn, rounded once, ties included;
  elsewhere it is faithful with the bound of the arctangent, and never beyond
  the eighth of a turn that ends the octant of the point. See
  [the angle in turns](../math/wide-atan.md#the-angle-in-turns).

- **The degrees and the radians** are correctly rounded, as on 32 bits: the
  exact product of the raw integer by `180 / pi` or `pi / 180`, rounded once.
  The factor is held on 128 fraction bits, which leaves its error five times
  below the distance from any product to a rounding boundary.
  [Degrees and radians](../math/angles.md) gives the distances.

- **A value that fits 32 bits** gives, through the 64-bit type of the same
  format, the result of the 32-bit function or its neighbour: both are faithful
  and each kernel has its own bound, so the two may differ by one step where the
  true result is beside a representable value or a half step.

- **Cost**: about forty 64-bit multiplications for a sine or a cosine and no
  division; about fifty and four divisions of 128 bits through one reciprocal
  for an arctangent, at the instruction counts of [Cost](../guide/cost.md).

## Dec64 only

| Function                                | Result                                                                                                                                                               |
| --------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `Display`                               | sign, integer part, and for `D > 0` a point and exactly `D` digits; the flags of `Dec32`                                                                             |
| `parse(text)` (a `const fn`), `FromStr` | the grammar and the errors of `Dec32::parse`; exact, nothing is rounded                                                                                              |
| `checked_text(&mut buf)` (a `const fn`) | the bytes of the `Display` text at the start of `buf`, without `core::fmt`; `None` if `buf` is too short, never with `TEXT_LEN` bytes (20 for `D = 0`, 21 otherwise) |
| `checked_to_fx::<F>(mode)`              | `fit(round(raw * 2^F / 10^D, mode))`                                                                                                                                 |
| `saturating_to_fx::<F>(mode)`           | `sat(round(raw * 2^F / 10^D, mode))`                                                                                                                                 |
| `checked_to_dec32()`                    | the same value as a `Dec32<D>`; `None` if the raw integer leaves `i32`; needs `D <= 9`                                                                               |
| `saturating_to_dec32()`                 | the same, clamped to the range of `Dec32<D>`                                                                                                                         |

`parse(display(a)) == a` for every value.

`Debug` of the 64-bit types has the form of the 32-bit ones: the type with its
format, then the exact decimal value or the raw integer, as a tuple struct
(`Dec64<4>(12.3400)`, `Fx64<32>(raw 4294967296)`, `FxDisplay64<4>(0.3333)`).
`{:#?}` and the flags behave as for [`Dec32`](dec.md) and [`Fx32`](fx.md).

## Fx64 only

| Function                       | Result                                                                                      |
| ------------------------------ | ------------------------------------------------------------------------------------------- |
| `checked_to_dec::<D>(mode)`    | `fit(round(raw * 10^D / 2^F, mode))`                                                        |
| `saturating_to_dec::<D>(mode)` | `sat(round(raw * 10^D / 2^F, mode))`                                                        |
| `checked_to_fx32()`            | the same value as an `Fx32<F>`; `None` if the raw integer leaves `i32`; needs `F <= 30`     |
| `saturating_to_fx32()`         | the same, clamped to the range of `Fx32<F>`                                                 |
| `display::<DIGITS>(mode)`      | `round(raw * 10^DIGITS / 2^F, mode)`, as an `FxDisplay64<DIGITS>` that implements `Display` |
| `parse(text, mode)`            | the grammar, the contract and the errors of `Fx32::parse`: the whole text, rounded once     |

`parse` reads any number of fractional digits with integers below `2^66`, one
128-bit division by ten per digit.

`display` is the 64-bit form of [`Fx32::display`](fx.md): the value rounded once
to `DIGITS` decimal digits (`DIGITS <= 18`, checked at compile time), written
with the sign, the integer part and exactly `DIGITS` fractional digits. A value
that rounds to zero is written without a sign, and the formatter flags are
ignored. The rounded value is held on 128 bits (`scaled()` returns it, at most
`2^63 * 10^DIGITS` in magnitude), so the function cannot fail, where
`checked_to_dec` returns `None` once the decimal leaves `i64`. The text is exact
when `DIGITS >= F`. A value that fits 32 bits gives the text of `Fx32::display`.
Writing the text divides the magnitude once by `10^DIGITS`, with a reciprocal
prepared when the program is compiled.

## On the 32-bit types

`Dec32<D>::to_dec64()` and `Fx32<F>::to_fx64()`: the same value on 64 bits,
exact, never fails.

## Exponentials and logarithms

On both types, with `S` the scale of the format:

| Function                                                                  | Result                                                                            | Fails                                                              |
| ------------------------------------------------------------------------- | --------------------------------------------------------------------------------- | ------------------------------------------------------------------ |
| `checked_exp(mode)`                                                       | `e^x * S`, faithful (error bound `2^-34` of a step)                               | `None` if the result does not fit                                  |
| `checked_exp2(mode)`                                                      | `2^x * S`, faithful; exact power rounded once for an integer `x`                  | `None` if the result does not fit                                  |
| `checked_exp10(mode)`                                                     | `10^x * S`, faithful; exact for an integer `x` whose power is a value             | `None` if the result does not fit                                  |
| `saturating_exp(mode)`, `saturating_exp2(mode)`, `saturating_exp10(mode)` | the three exponentials, `MAX` where the result does not fit                       | never                                                              |
| `checked_ln(mode)`                                                        | `ln(x) * S`, faithful (error bound `2^-37` of a step)                             | `None` for zero or a negative value, or if the result does not fit |
| `checked_log2(mode)`                                                      | `log2(x) * S`, faithful; exact for a power of two                                 | `None` for zero or a negative value, or if the result does not fit |
| `checked_log10(mode)`                                                     | `log10(x) * S`, faithful; exact for a power of ten                                | `None` for zero or a negative value, or if the result does not fit |
| `saturating_ln(mode)`, `saturating_log2(mode)`, `saturating_log10(mode)`  | the three logarithms, `MIN` where the result does not fit (a value close to zero) | `None` for zero or a negative value, only                          |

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

| Function                    | Result                                                                                                                                             | Fails                                                                                                              |
| --------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------ |
| `checked_powi(n, mode)`     | `x^n` for an integer `n`; exact when the result is a small fraction, faithful otherwise                                                            | `None` if the result does not fit, and for zero to a negative power                                                |
| `saturating_powi(n, mode)`  | the same, `MIN` for an odd power of a negative value that does not fit, `MAX` for any other that does not                                          | `None` for zero to a negative power, only                                                                          |
| `checked_pow(exp, mode)`    | `x^y` for an exponent of the same format; an integer exponent gives `checked_powi`; exact for a rational result of small terms, faithful otherwise | `None` if the result does not fit, for zero to a negative power, and for a negative `x` with a fractional exponent |
| `saturating_pow(exp, mode)` | the same, clamped as `saturating_powi`                                                                                                             | `None` for zero to a negative power and for a negative base with an exponent that is not an integer, only          |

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
  `x = (s / t)^b`; it is then `(s / t)^n`, exact under the rule of
  `checked_powi`. Everything else is faithful, with the same bound.
- **Against the 32-bit powers**: on a value and an exponent that fit 32 bits,
  the result is the same wherever the 32-bit power is a fixed case or correctly
  rounded, and at most one step away elsewhere.
- **Cost**: two 64-bit divisions to reduce the argument; then either a few
  64-bit products and one 128-bit rounded division, or about sixty 64-bit
  multiplications. A fractional exponent adds the exact roots of the base: a few
  tests, then square roots or a short search. See [Cost](../guide/cost.md).

## Interpolation

On both types, with the contract of the 32-bit functions
([Linear interpolation](../math/interpolation.md)):

| Function                            | Result                                                                                                               | Fails                                                         |
| ----------------------------------- | -------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------- |
| `checked_lerp(to, t, mode)`         | `round(a + (b - a) * t / S_T, mode)`, `t` a value of the same type with its own scale                                | `None` if `t` is outside `[0, 1]`                             |
| `checked_interp(&xs, &ys, mode)`    | piecewise-linear table value at `self`, rounded once                                                                 | `None` outside the table, or for an empty or mismatched table |
| `saturating_interp(&xs, &ys, mode)` | the same with the table held at its ends: the first value below the first point, the last value above the last point | `None` for an empty or mismatched table, only                 |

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

`FxDisplay64` implements `Display` only: the text of a 64-bit binary value in a
byte buffer (`checked_text`) exists for `Fx32` only. The signals and the filters
of the 64-bit types are in [Signals](signal.md) and [Filters](filter.md).

## Checked by

- Harnesses `dec64_sign_ordering` and `fx64_sign_ordering` (the sign helpers,
  the distance and the mean, every pair of `i64` and every mode),
  `wide_div_round_small` (the 128-bit division kernel: every 8-bit dividend,
  divisors 1 to 15, against the definition of each mode),
  `wide_shr_round_definition` (the shift kernel: every dividend of a magnitude
  up to 2^126 and every shift), `wide_fit_and_sat` (every `i128`),
  `wide_exact_ops_total` (sums, differences, negation, absolute value, widening
  and narrowing against the 128-bit result: every pair of `i64`),
  `wide_scaling_total` (`checked_from_int` and `checked_rescale` against the
  exact multiple, `round_to_int`: every `i64`), `wide_int_factors_total` (no
  panic in the integer factors, and when the product fits: every pair of `i64`),
  `dec64_euclid_range` (the Euclidean quotient and remainder: `None` exactly
  where stated and the remainder in `[0, |b|)`, every pair of `i64`),
  `dec64_euclid_identity` (`a = q * b + r`: every pair of 8-bit values),
  `sum_accumulator_exact` (the accumulator of the 64-bit dot product: every four
  128-bit terms), `wide_sum_dot_total` (sum and dot product of two terms, every
  `i64`: no panic, the sum exact), `wide_dot_small` (the value of the dot
  product on 8-bit operands), `wide_mul_add_total` (`a * b + c`, every triple of
  `i64`: no panic, and the two forms agree), `wide_mul_add_small` (its value on
  8-bit operands), `fx64_fract_exact` (`fract` is the remainder of the division
  towards zero: every `i64`), `dec64_fract_exact` (the same for the decimal:
  every value that fits 32 bits; the rest of the range rests on the oracle
  tests), `fx64_mul_total` (every pair of `i64`: no panic, and the checked and
  saturating forms agree), `wide_mul_div_small` (products and quotients of both
  types on 8-bit raw values, against the definition), `wide_conversions_small`
  (both conversions on 16-bit raw values), `dec64_parse_total` (every text of up
  to four bytes: no panic, and the value or the error of `Dec32`),
  `fx64_display_bound` (`display`: every `i64` without a dropped bit and with no
  digit, against the exact value; 16-bit raw values against the definition of
  each mode).
- `Debug`: unit tests `debug_of_the_wide_types_is_that_of_the_narrow_ones` and
  `debug_of_a_wide_signal_shows_its_values` in `src/debug.rs`; oracle tests
  `debug` of each `Fx64` and `Dec64` format (an independent reader gets the raw
  integer back from the plain and the pretty text) and the `fx64_display` tests
  (`FxDisplay64`); grid tests `grid_fx64` and `grid_dec64` (every `F`, every
  `D`); the harness `type_name_total` listed for [`Dec32`](dec.md). The
  panic-freedom check links `{:?}` and `{:#?}` of every type.
- Harnesses of the functions: `wide_isqrt_rem_definition` (the 128-bit integer
  root: every 16-bit radicand), `wide_isqrt_rem_high_radicands` (eight free bits
  at the top of a radicand below 2^125), `wide_isqrt_rem_two_words` (eight free
  bits in each 64-bit word), `wide_isqrt_rem_total` (no panic: every `u128`),
  `wide_isqrt_rem_half_definition` (the root of a half word: every `u32` from
  2^30), `wide_isqrt_rem_word_total` and `wide_isqrt_normalized_total` (the two
  steps by division: no panic, every word from 2^62 and every two words from
  2^126), `wide_round_magnitude_definition` (the rounding of a quotient given by
  its magnitudes: 8-bit quotient, 4-bit divisor, against the definition of each
  mode), `wide_round_magnitude_total` (its whole domain: no panic, the quotient
  or the next integer), `wide_sqrt_correctly_rounded` (`Fx64<8>` and `Dec64<2>`:
  every 12-bit raw value, by squaring), `wide_sqrt_total` (every `i64` in
  `Fx64<62>`, every 16-bit multiple of 2^48 in `Dec64<18>`: no panic, `None`
  exactly for a negative value), `wide_recip_small` (8-bit raw values, against
  the definition), `wide_hypot_correctly_rounded_8` (every pair of 8-bit legs,
  by squaring), `wide_hypot_total` (no panic at the top of the range: one leg a
  multiple of 2^56, the other among six values), `wide_mul_to_small` and
  `wide_div_to_small` (8-bit raw values, the divisors of a quotient from -8 to
  7, scaled up and down, against the definition), `fx64_mul_to_total` (every
  pair of `i64`: no panic, checked and saturating forms agree),
  `dec64_mul_to_two_divisions_small` (a step of 10^19: the two divisions against
  the definition), `fx64_div_to_range` (the widest factor, every `i64` dividend:
  where the numerator leaves 128 bits).
- `sin`, `cos`: harnesses `trig64_reduce_total`, `trig64_series_total`,
  `trig64_zero`, `trig64_small_total`; unit tests `trig_known_values` and those
  of `src/trig64.rs` (the constants recomputed by the reference, the closest
  approach to a multiple of `pi / 2` in every format, the measured error of the
  kernel asserted against its bound, the rounding table with one column per
  mode); oracle tests `trig64_*` and `trig64_narrow_*`; grid test `grid_trig64`;
  exhaustive test `trig64_small_arguments`.
- `sin_cos`, `sin_turns`, `cos_turns`, `sin_cos_turns`: harnesses
  `turns64_fx_reduce_total`, `turns64_quarters_exact`, `turns64_small_total`;
  unit tests of `src/trig64.rs` (`inverse_powers_of_ten`,
  `binary_turns_reduce_exactly`, `decimal_turns_reduce_within_the_bound`,
  `quarter_turns_are_exact`, `turns_round_once_in_every_mode`,
  `the_pair_is_the_two_calls`); oracle tests `turns64_*` and `trig64_narrow_*`;
  grid test `grid_turns64`.
- `checked_atan2`, `atan`: harnesses `atan64_fixed_cases`,
  `atan64_first_octant_total`, `atan64_interval_small`; unit tests
  `atan_known_values` and those of `src/atan64.rs` (the tables recomputed by the
  reference, the measured error of the kernel asserted against its derived
  bound, the rounding table with one column per mode); oracle tests `atan64_*`
  and `trig64_narrow_*`; grid test `grid_atan64`; exhaustive test
  `atan2_64_small_arguments`.
- `checked_atan2_turns`, `atan_turns`: harnesses `atan_turns_eighths_total`,
  `atan64_turns_fixed_cases`, `atan64_turns_interval_small`; unit tests of
  `src/atan64.rs` (`inverse_of_a_turn`, `turns_of_the_origin`,
  `turns_on_the_eight_directions_round_once`, `turns_round_once_in_every_mode`);
  oracle tests `atan_turns64_*`; grid test `grid_atan_turns64`.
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
  (`display`, `parse_grammar`, `parse_reads_back_display` for the decimal;
  `dec64_flags` and `without_digits_the_flags_are_those_of_an_integer` for the
  formatter flags); `display_rounds_once` with one column per mode and
  `display_is_the_32_bit_text` for the binary, in `src/fx64.rs`.
- `Fx64::parse`: harnesses `fx_parse_total` and `scale_fraction_exact`, the unit
  tests of `src/parse.rs`, oracle tests `fx64_parse_*` (against the rounding of
  an exact integer quotient computed without a width limit), grid test
  `grid_fx64_parse` (every `F`), exhaustive test `fx_parse_short_texts`,
  `compile_fail` doctest for `F = 63`. See [`Fx32::parse`](fx.md).
- Unit tests of the functions: in `src/int128.rs`, `round_magnitude_wide_table`
  (one column per mode, both signs), `isqrt_rem_wide_at_every_bit_length`,
  `isqrt_rem_wide_table`, `isqrt_rem_wide_is_the_root`, `isqrt_rem_half_table`,
  `isqrt_rem_word_table`, `isqrt_by_division_is_the_root`,
  `sqrt_round_wide_table` (one column per mode); in `src/fx64.rs` and
  `src/dec64.rs`, `sqrt_known_values`, `recip_known_values`,
  `hypot_known_values`, `mul_to_formats`, `mul_to_range`, `div_to_formats`,
  `div_to_range`, and `mul_to_two_divisions` for the decimal.
- `Dec64::checked_text`: harness `text_bytes_wide_total` (every magnitude of an
  `i64`, sign, number of digits up to 18 and buffer of up to 22 bytes) and
  `text_bytes_value`, the unit tests of `src/buffer.rs`, oracle tests
  `text_bytes_*::dec64` and `text_bytes_wide_*`, grid test `grid_text_bytes`
  (every `D`), exhaustive test `text_bytes_small_values`, the link check
  `checks/no-fmt/check.sh`. See [`Dec32::checked_text`](dec.md).
- Oracle tests `fx64_*` and `dec64_*` (`mul`, `div`, `sums`, `integers`,
  `euclid`, `rescale`; `text` and `parse` for the decimal), `conv64_*` (`to_fx`,
  `to_dec`, `monotonic`), `roundtrip64_*`, `narrow_and_widen`, against a
  definition of the modes read on the remainder (`is_rounded_quotient_wide`),
  itself compared with the 64-bit definition by `wide_reference_agrees`.
- Oracle tests of the functions, `roots64_*` (`sqrt`, `sqrt_of_a_square`,
  `sqrt_is_monotonic`, `recip`, `hypot`), `to64_*` (`mul_to`, `div_to`),
  `same_as_fx32_*` and `same_as_dec32_*` (the 32-bit function on the same value
  gives the same result), against a 256-bit reference (`tests/common/wide.rs`)
  whose own arithmetic is checked by `reference_256_is_sound`.
- Grid tests `grid_fx64` (every `F`), `grid_dec64` (every `D`), `grid_conv64`
  (all 1197 pairs of a `D` and an `F`, with the round trip of W4 and the
  exactness of the conversion to decimal for `D >= F`), with a reference that
  computes the rounding where the oracle checks a candidate against the
  definition.
- Grid tests of the functions: `grid_roots64` (every `F` and every `D`),
  `grid_hypot64`, `grid_fx64_to` and `grid_dec64_to` (triples of formats that
  reach every path: scaled up, scaled down, one division and two).
- Exhaustive tests `wide_functions_small_values`, `wide_types_small_values`,
  `dec64_parses_as_dec32`, `display_flags_short_texts`.
- `compile_fail` doctests: `Fx64::<63>` and `Dec64::<19>` cannot be built, as an
  operand or as the result of `checked_mul_to`; `Fx64::<40>` and `Dec64::<12>`
  cannot be narrowed.
- `checked_exp`, `checked_exp2`, `checked_exp10`: harnesses
  `exp64_exact_points`, `exp64_reduce_total`, `exp64_kernel_total`,
  `exp64_round_total`, `wide_mul_high_small_limbs`; unit tests
  `exp_known_values`, `exp_exact_points_and_ends` and those of `src/exp64.rs`
  (the constants recomputed by the reference, the measured error of the kernel
  asserted against its bound, the rounding table with one column per mode);
  oracle tests `exp64_*`; grid test `grid_exp64`; exhaustive test
  `exp64_small_formats`.
- The saturating forms of the operations that fail on an overflow only
  (`saturating_from_int`, `saturating_mul_int`, `saturating_sum`,
  `saturating_rescale`, `saturating_hypot`, `saturating_exp`, `saturating_exp2`,
  `saturating_exp10`, `saturating_to_dec32`, `saturating_to_fx32`): harnesses
  `wide_saturating_overflow_total`, `saturating_mul_int_total` (the exact wide
  result clamped, for every input); unit test
  `saturating_forms_clamp_on_the_side_of_the_true_result`; oracle tests of
  `tests/oracle_saturating.rs`; grid tests of `tests/grid_saturating.rs`. The
  hypotenuse and the exponentials are compared with their checked forms by the
  tests, not by a harness.
- The saturating forms that keep `None` for an operation without a value
  (`saturating_recip`, `saturating_div_int`, `saturating_div_euclid`,
  `saturating_ln`, `saturating_log2`, `saturating_log10`, `saturating_powi`,
  `saturating_pow`, `saturating_dot`, `saturating_atan2`): harnesses
  `wide_saturating_quotients_small`, `wide_saturating_dot_small` (the quotients,
  the reciprocal and the dot product of two terms, for the 8-bit raw values and
  the two ends); unit test
  `saturating_forms_keep_none_for_an_operation_without_a_value`; oracle tests
  `*_domain` and `*_atan2` of `tests/oracle_saturating.rs`; grid tests of the
  same names in `tests/grid_saturating.rs`. The logarithms, the powers and the
  angle are compared with their checked forms by the tests, not by a harness.
- `saturating_interp`: harness `wide_saturating_interp_ends` (a table of two
  points, every value at or outside its ends); unit test
  `saturating_interp_holds_the_table_at_its_ends`; oracle tests `*_interp` of
  `tests/oracle_saturating.rs`; grid tests of the same names in
  `tests/grid_saturating.rs`.
- `checked_ln`, `checked_log2`, `checked_log10`: harnesses `log64_exact_points`,
  `log64_of_non_positive_is_none`, `log64_kernel_total`, `log64_round_total`;
  unit tests `log_known_values`, `log_exact_points_and_ends` and those of
  `src/log64.rs`; oracle tests `log64_*`; grid test `grid_log64`; exhaustive
  test `log64_small_arguments`.
- `checked_powi`, `checked_pow`: harnesses `powi64_trivial`,
  `powi64_square_is_the_product`, `pow64_of_zero`, `pow64_of_zero_dec`,
  `pow64_exponent_total`, `pow64_log_total`, `pow64_log_total_dec`,
  `pow64_wide_power_small`, `pow64_times_small_limbs`, `pow64_reduced`, and
  `pow_root_small`, `pow_root_square_total`, `pow_root_large_index`,
  `pow_scale_root` and `pow_even_power_residue` for the root, which the two
  widths share; unit tests `powi_known_values`, `pow_known_values` and those of
  `src/pow64.rs` (the constants recomputed by the reference, the measured error
  of the logarithm asserted against its bound, the exact path and the directed
  modes beside one with one column per mode), `magnitude_of_the_lowest_value` in
  `src/exp64.rs`; oracle tests `powi64_*` and `pow64_*` (with
  `square_is_the_product` and `integer_exponent`), and `pow64_narrow_*` against
  the 32-bit powers; grid tests `grid_powi64` and `grid_pow64`; exhaustive tests
  `powi64_small_arguments` and `pow64_small_arguments`.
- Against the 32-bit functions: oracle tests `explog64_narrow_*` (a value that
  fits 32 bits, in four formats of each type: the two results are at most one
  step apart, since both are faithful to the same value and neither is correctly
  rounded; where the 32-bit result leaves its range the 64-bit one is at that
  end or beyond).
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
- `checked_to_degrees`, `saturating_to_degrees`, `to_radians`: harnesses
  `wide_angle_total`, `angle_small`; unit tests of `src/angle.rs` (the factors
  recomputed by the reference, the rounding table with one column per mode, the
  products closest to a tie, the ends of the range); `just consts-check` for the
  margins; oracle tests `angle64_*`; grid test `grid_angle64`.
