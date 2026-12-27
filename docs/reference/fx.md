# Fx32\<F\>

`value = raw * 2^-F`, `raw: i32`, `F <= 30`. A larger `F` is a build error as
soon as a value is constructed. The sign bit counts in the integer part:
`Fx32<24>` is Q8.24. `Fx32::<F>::SCALE` is `2^F`. `Debug` names the type with
its fractional bits and writes the raw integer, which is exact:
`Fx32<24>(raw 8388608)`, in the form of a tuple struct (`{:#?}` spreads it over
three lines, `{:x?}` writes the integer in hexadecimal). `FxDisplay<DIGITS>`
shows its rounded value, `FxDisplay<4>(0.3333)`. There is no `Display` on the
type: a binary fraction is printed through `display::<DIGITS>(mode)`, or by
converting to `Dec32`, with an explicit rounding mode either way.

| Operation                                                                 | Result                                                                                                                                                           | Fails / saturates when                                                                                             |
| ------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------ |
| `from_raw`, `raw`                                                         | the raw integer, unchanged                                                                                                                                       | never                                                                                                              |
| `checked_from_int(int)`                                                   | the value equal to `int`                                                                                                                                         | `None` if `int * 2^F` does not fit in `i32`                                                                        |
| `saturating_from_int(int)`                                                | the same with `sat`                                                                                                                                              | never                                                                                                              |
| `checked_sum(&xs)`                                                        | `fit(xs[0] + xs[1] + ...)`, exact; zero for an empty slice                                                                                                       | `None` if the total does not fit; never for a partial sum                                                          |
| `saturating_sum(&xs)`                                                     | `sat` of the same exact total                                                                                                                                    | never                                                                                                              |
| `checked_dot(&xs, &ys, mode)`                                             | `fit(round((xs[0] * ys[0] + xs[1] * ys[1] + ...) / 2^F, mode))`: one rounding, of the exact total                                                                | `None` if the lengths differ or the rounded total does not fit                                                     |
| `saturating_dot(&xs, &ys, mode)`                                          | the same with `sat`                                                                                                                                              | `None` if the lengths differ, only                                                                                 |
| `checked_add`, `checked_sub`                                              | exact sum or difference                                                                                                                                          | `None` if it does not fit in `i32`                                                                                 |
| `saturating_add`, `saturating_sub`                                        | exact, clamped to `[MIN, MAX]`                                                                                                                                   | clamps                                                                                                             |
| `checked_neg`, `checked_abs`                                              | exact                                                                                                                                                            | `None` for `Fx32::MIN`                                                                                             |
| `signum()`, `is_zero()`, `is_negative()`                                  | the sign as the integer `-1`, `0` or `1`; the two tests                                                                                                          | never                                                                                                              |
| `saturating_neg()`, `saturating_abs()`                                    | exact, clamped                                                                                                                                                   | `MAX` for `MIN`                                                                                                    |
| `checked_abs_diff(rhs)`, `saturating_abs_diff(rhs)`                       | the exact distance between the two values                                                                                                                        | `None`, or `MAX`, if the distance exceeds `MAX`                                                                    |
| `midpoint(rhs, mode)`                                                     | `round((a + b) / 2, mode)`, without forming the sum                                                                                                              | never; the result lies between the operands                                                                        |
| `==`, `<`, `cmp`                                                          | order of the values (same `F` only)                                                                                                                              | never                                                                                                              |
| `checked_mul_add(b, c, mode)`                                             | `fit(round((a * b + c * 2^F) / 2^F, mode))`: product and sum exact, one rounding, of the sum                                                                     | `None` if the rounded sum does not fit                                                                             |
| `saturating_mul_add(b, c, mode)`                                          | the same with `sat`                                                                                                                                              | never                                                                                                              |
| `checked_mul_int(k)`                                                      | exact product with the integer `k`                                                                                                                               | `None` if it does not fit in `i32`                                                                                 |
| `saturating_mul_int(k)`                                                   | the same with `sat`                                                                                                                                              | never                                                                                                              |
| `checked_div_int(k, mode)`                                                | `round(raw / k, mode)`                                                                                                                                           | `None` if `k == 0`, or for `MIN / -1`                                                                              |
| `saturating_div_int(k, mode)`                                             | the same, `MAX` for `MIN / -1`                                                                                                                                   | `None` if `k == 0`, only                                                                                           |
| `checked_div_euclid(b)`                                                   | the integer `q` of `a = q * b + r`, `0 <= r < abs(b)`, as an `i32`                                                                                               | `None` for `b == 0` and for `MIN` by the value of raw `-1`                                                         |
| `saturating_div_euclid(b)`                                                | the same, `i32::MAX` for `MIN / -ULP`                                                                                                                            | `None` for a zero divisor, only                                                                                    |
| `checked_rem_euclid(b)`                                                   | that `r`, exact, at the scale of the operands                                                                                                                    | `None` for `b == 0`                                                                                                |
| `saturating_mul(rhs, mode)`                                               | `sat(round(a * b / 2^F, mode))`                                                                                                                                  | clamps to `MIN` or `MAX` by the sign of the product                                                                |
| `checked_mul(rhs, mode)`                                                  | `round(a * b / 2^F, mode)`                                                                                                                                       | `None` if the rounded product does not fit                                                                         |
| `saturating_mul_to::<G, OUT>(rhs, m)`                                     | product of `Fx32<F>` and `Fx32<G>` in `OUT`                                                                                                                      | clamps to the range of `Fx32<OUT>`                                                                                 |
| `checked_mul_to::<G, OUT>(rhs, m)`                                        | the same product, not clamped                                                                                                                                    | `None` if it does not fit in `Fx32<OUT>`                                                                           |
| `checked_div_to::<G, OUT>(rhs, m)`                                        | quotient of `Fx32<F>` by `Fx32<G>` in `OUT`                                                                                                                      | `None` if `b == 0` or the quotient does not fit                                                                    |
| `saturating_div_to::<G, OUT>(rhs, m)`                                     | the same quotient, clamped                                                                                                                                       | `None` if `b == 0` only; clamps to the range of `Fx32<OUT>`                                                        |
| `checked_div(rhs, mode)`                                                  | `round(a * 2^F / b, mode)`                                                                                                                                       | `None` if `b == 0` or the quotient does not fit                                                                    |
| `saturating_div(rhs, mode)`                                               | `sat(round(a * 2^F / b, mode))`                                                                                                                                  | `None` if `b == 0` only; clamps to `MIN` or `MAX` by the sign of the quotient                                      |
| `checked_sqrt(mode)`                                                      | `round(sqrt(raw * 2^F), mode)`, correctly rounded                                                                                                                | `None` for a negative value only                                                                                   |
| `checked_recip(mode)`                                                     | `round(2^(2F) / raw, mode)`, correctly rounded                                                                                                                   | `None` for zero, or if the result does not fit                                                                     |
| `saturating_recip(mode)`                                                  | the same with `sat`                                                                                                                                              | `None` for zero, only                                                                                              |
| `checked_hypot(rhs, mode)`                                                | `round(sqrt(a^2 + b^2), mode)` on raw values, correctly rounded                                                                                                  | `None` if the rounded result does not fit                                                                          |
| `saturating_hypot(rhs, mode)`                                             | the same, `MAX` where the rounded length does not fit                                                                                                            | never                                                                                                              |
| `checked_exp(mode)`                                                       | `e^x * 2^F`, faithful (error bound `2^-25` of a step)                                                                                                            | `None` if the result does not fit                                                                                  |
| `checked_exp2(mode)`                                                      | `2^x * 2^F`, faithful; exact power rounded once for an integer `x`                                                                                               | `None` if the result does not fit                                                                                  |
| `checked_exp10(mode)`                                                     | `10^x * 2^F`, faithful; exact for an integer `x >= 0`                                                                                                            | `None` if the result does not fit                                                                                  |
| `saturating_exp(mode)`, `saturating_exp2(mode)`, `saturating_exp10(mode)` | the three exponentials, `MAX` where the result does not fit                                                                                                      | never                                                                                                              |
| `checked_ln(mode)`                                                        | `ln(x) * 2^F`, faithful (error bound `2^-26` of a step, `2^-19` for `F <= 16`)                                                                                   | `None` for zero or a negative value, or if the result does not fit                                                 |
| `checked_log2(mode)`                                                      | `log2(x) * 2^F`, faithful; exact for a power of two                                                                                                              | `None` for zero or a negative value, or if the result does not fit                                                 |
| `checked_log10(mode)`                                                     | `log10(x) * 2^F`, faithful; exact for a power of ten                                                                                                             | `None` for zero or a negative value, or if the result does not fit                                                 |
| `saturating_ln(mode)`, `saturating_log2(mode)`, `saturating_log10(mode)`  | the three logarithms, `MIN` where the result does not fit (a value close to zero)                                                                                | `None` for zero or a negative value, only                                                                          |
| `checked_powi(n, mode)`                                                   | `x^n` for an integer `n`; exact when the result is a small fraction, faithful otherwise                                                                          | `None` if the result does not fit, and for zero to a negative power                                                |
| `saturating_powi(n, mode)`                                                | the same, `MIN` for an odd power of a negative value that does not fit, `MAX` for any other that does not                                                        | `None` for zero to a negative power, only                                                                          |
| `checked_pow(exp, mode)`                                                  | `x^y` for an exponent of the same format; an integer exponent gives `checked_powi`; exact for a rational result of small terms, faithful otherwise               | `None` if the result does not fit, for zero to a negative power, and for a negative `x` with a fractional exponent |
| `saturating_pow(exp, mode)`                                               | the same, clamped as `saturating_powi`                                                                                                                           | `None` for zero to a negative power and for a negative base with an exponent that is not an integer, only          |
| `sin(mode)`, `cos(mode)`                                                  | `sin(x) * 2^F` and `cos(x) * 2^F` for an angle in radians, faithful; `sin(0) = 0` and `cos(0) = 1` exactly; never above one in magnitude                         | never: the result always fits                                                                                      |
| `sin_cos(mode)`                                                           | the pair `(sin, cos)` from one reduction of the angle: the two values of `sin` and `cos`                                                                         | never                                                                                                              |
| `sin_turns(mode)`, `cos_turns(mode)`                                      | `sin(2 pi x) * 2^F` and `cos(2 pi x) * 2^F` for an angle in turns, faithful; 0, 1 or -1 exactly at a whole number of quarter turns; never above one in magnitude | never: the result always fits                                                                                      |
| `sin_cos_turns(mode)`                                                     | the pair `(sin_turns, cos_turns)` from one reduction                                                                                                             | never                                                                                                              |
| `checked_atan2(x, mode)`                                                  | the angle of the point `(x, self)` in radians, in `(-pi, pi]`, times `2^F`, faithful; zero exactly on the positive `x` axis                                      | `None` for `x = self = 0`, and if the result does not fit (only in `Fx32<30>`)                                     |
| `saturating_atan2(x, mode)`                                               | the same, `MIN` or `MAX` on the side of the angle where it does not fit                                                                                          | `None` when both are zero, only                                                                                    |
| `atan(mode)`                                                              | `atan(x) * 2^F`, faithful; `atan(0) = 0` exactly; never above its argument in magnitude                                                                          | never: the result always fits                                                                                      |
| `checked_atan2_turns(x, mode)`                                            | the angle of the point `(x, self)` in turns, in `(-1/2, 1/2]`, times `2^F`: faithful, and the eighths of a turn rounded once on the axes and the diagonals       | `None` for `self = x = 0` only                                                                                     |
| `atan_turns(mode)`                                                        | `atan(x) / (2 pi) * 2^F`, in `(-1/4, 1/4)`, faithful; `atan_turns(0) = 0`                                                                                        | never                                                                                                              |
| `checked_to_degrees(mode)`                                                | `fit(round(raw * 180 / pi, mode))`: radians to degrees, correctly rounded                                                                                        | `None` if it does not fit in `i32` (the result is about 57.3 times the input)                                      |
| `saturating_to_degrees(mode)`                                             | the same with `sat`                                                                                                                                              | never                                                                                                              |
| `to_radians(mode)`                                                        | `round(raw * pi / 180, mode)`: degrees to radians, correctly rounded                                                                                             | never: the result is smaller than the input                                                                        |
| `checked_lerp(to, t, mode)`                                               | `round(a + (b - a) * t / 2^T, mode)`, `t` a `Fx32<T>`                                                                                                            | `None` if `t` is outside `[0, 1]`                                                                                  |
| `checked_interp(&xs, &ys, mode)`                                          | piecewise-linear table value at `self`, rounded once                                                                                                             | `None` outside the table, or for an empty or mismatched table                                                      |
| `saturating_interp(&xs, &ys, mode)`                                       | the same with the table held at its ends: the first value below the first point, the last value above the last point                                             | `None` for an empty or mismatched table, only                                                                      |
| `round_to_int(mode)`                                                      | `round(raw / 2^F, mode)` as `i32`                                                                                                                                | never                                                                                                              |
| `fract()`                                                                 | `raw mod 2^F` of the sign of the value: the value less its integer part towards zero, exact                                                                      |                                                                                                                    |
| `checked_rescale::<F2>(mode)`                                             | same value with `F2` fractional bits                                                                                                                             | `None` if the result does not fit                                                                                  |
| `saturating_rescale::<F2>(mode)`                                          | the same, clamped to the range of the new format                                                                                                                 | never                                                                                                              |
| `display::<DIGITS>(mode)`                                                 | `round(raw * 10^DIGITS / 2^F, mode)`, as an `FxDisplay<DIGITS>` that implements `Display`                                                                        | never; `DIGITS <= 9` at compile time                                                                               |
| `parse(text, mode)` (a `const fn`)                                        | `round(v * 2^F, mode)` for the exact decimal value `v` of the whole text                                                                                         | `Err(Invalid)` outside the grammar, `Err(OutOfRange)` if the rounded value does not fit                            |
| `display(..).checked_text(&mut buf)`                                      | the bytes of that text at the start of `buf`, without `core::fmt` (a `const fn`)                                                                                 | `None` if `buf` is shorter than the text; never with `FxDisplay::TEXT_LEN` bytes                                   |

`midpoint` is exact when the raw sum is even. When it is odd the mean is half a
raw step from two values, so the error is exactly half a step and `mode` picks
the side: it is a tie, which the three nearest modes settle differently. Cost: a
few instructions, with no multiplication or division. `signum` returns an
integer so that `checked_mul_int` applies it exactly.

- **Error** of `saturating_mul`, `checked_mul` and `checked_div` when not
  saturated or `None`: directed modes less than `2^-F`; nearest modes at most
  `2^-(F+1)`.
- **`checked_mul_add`** computes `a * b + c` with one rounding: the product
  keeps all its digits, `c` is added exactly, and the sum is rounded. Its error
  is that of `checked_mul`. Against `checked_mul` then `checked_add` it differs
  in two ways: the mode applies to the sum (`Trunc` goes towards zero of the
  result, and a tie is a tie of the result), and a product outside the range is
  not refused when the sum is inside. `saturating_mul_add` clamps the rounded
  sum.
- **`saturating_mul_to`** computes `sat(round(a * b * 2^(OUT - F - G), mode))`.
  When `OUT >= F + G` the product is exact and `mode` is unused. The result
  format is given by the binding (`let c: Fx32<24> = a.saturating_mul_to(b, m)`)
  or explicitly. `checked_mul_to` is the same computation with `fit` in place of
  `sat`.
- **`checked_div_to`** computes `fit(round(a * 2^(OUT + G - F) / b, mode))`: the
  exact quotient of the two values, rounded once into `OUT`. When the exponent
  is negative the divisor is scaled instead, so nothing is rounded before the
  division. If the scaled numerator leaves `i64` the quotient is at least `2^32`
  in magnitude and the result is `None`. Error when `Some`: directed modes less
  than `2^-OUT`, nearest modes at most `2^-(OUT+1)`.
- **`fract`** is the exact fractional part, with the convention of `f64::fract`:
  it has the sign of the value, so `-1.5` gives `-0.5`, and
  `round_to_int(Trunc) + fract()` is the value. It takes no mode and never
  fails: its magnitude is below 1. For the part above the floor instead, add
  `ONE` to a negative result.
- **`checked_sum`** and **`checked_dot`** work on the exact total. The sum of
  the products is accumulated with all its digits and rounded once, so the error
  of a dot product is that of one product whatever the number of terms: less
  than one step in the directed modes, at most half a step in the nearest ones.
  A sum of `n` calls of `checked_mul` can be off by `n` times that. The total is
  held in 128 bits, which no slice can fill, so a slice of any length is
  accepted and only the final value is tested against the range: a partial sum
  beyond the range is not refused, unlike a chain of `checked_add`.
- **`checked_div_euclid`** and **`checked_rem_euclid`** are the Euclidean
  division of the integer types: `a = q * b + r` with `0 <= r < |b|`, whatever
  the signs. Both are exact and take no mode. The quotient is a count of whole
  `b`, so it is returned as an integer, not at the scale of the operands; the
  remainder brings a value into `[0, b)`, an angle into one turn for example.
  The remainder exists for every `b != 0`; the quotient is also `None` for `MIN`
  by the value of raw `-1`, the one that does not fit.
- **`saturating_div_to`** and **`saturating_div`** are the same computation with
  `sat` in place of `fit`: `Some(sat(round(a * 2^(OUT + G - F) / b, mode)))`.
  They return an `Option` because a quotient by zero has no sign and no size:
  there is no end of the range it lies beyond, so `b == 0` gives `None` and
  nothing else does. A quotient too large for the 64-bit working (the scaled
  numerator leaves `i64`, or it is `i64::MIN / -1`) clamps by the sign of
  `a * b`, without computing anything wider. A result equal to `MIN` or `MAX`
  may stand for any quotient beyond it.
- **`display`** rounds the value once to `DIGITS` decimal digits and returns it
  as an `FxDisplay<DIGITS>`: `scaled()` gives the rounded integer (units of
  `10^-DIGITS`, an `i64`), and `Display` writes the sign, the integer part and
  exactly `DIGITS` fractional digits. Width, fill, alignment, `0` and `+` are
  honoured as for [`Dec32`](dec.md); a precision does not round again (one above
  `DIGITS` adds zeros, one below is ignored). There is no `Display` on `Fx32`
  itself: a decimal text of a binary value is a rounding, and a rounding takes a
  mode. The text is exact when `DIGITS >= F`. It cannot fail, since
  `|raw * 10^9| < 2^61`; a value that rounds to zero is written without a sign.
  Error otherwise: directed modes less than `10^-DIGITS`, nearest modes at most
  half of it. Cost: one multiplication and one shift, then the divisions of the
  integer formatting.
- **`parse`** reads the grammar of `Dec32::parse` (an optional `-`, digits,
  optionally a point and digits; no `+`, exponent or space) with any number of
  fractional digits, and returns the correct rounding of the whole text: no
  digit is dropped before the rounding, so a text one digit above a tie rounds
  as above the tie, however long it is. A decimal text read into a binary value
  is a rounding, so the mode is explicit and there is no `FromStr`. Exact when
  the text is a multiple of `2^-F`, which every text written by `display` with
  `DIGITS >= F` is: that text is read back to the same value in every mode.
  Error otherwise: directed modes less than `2^-F`, nearest modes at most
  `2^-(F+1)`. `OutOfRange` is decided on the rounded value: in `Fx32<16>`,
  `"32767.99999999"` is `MAX` under `Floor` and out of range under `Ceil`.
  `TooManyDigits` is never returned. Cost: one pass over the text, with one
  64-bit division by ten per fractional digit, and no table; the working
  integers stay below `2^34`. See
  [the proof](../math/conversions.md#reading-a-decimal-text-into-a-binary-value).
- **`FxDisplay::checked_text`** writes the text of `Display` into a byte buffer
  the caller supplies and returns the written part, without `core::fmt` and in a
  `const fn`, with the contract of [`Dec32::checked_text`](dec.md): `None` when
  the buffer is shorter than the text, nothing written then, nothing written
  after the text. `FxDisplay::<DIGITS>::TEXT_LEN` is the length that always
  suffices: 11 bytes for `DIGITS = 0`, `12 + DIGITS` otherwise, reached by the
  least `Fx32<0>`. Cost: one 64-bit division by ten per character, after the
  rounding of `display`.
- **`checked_rescale`** to more bits multiplies by `2^(F2 - F)`, exactly, and
  ignores `mode`. To fewer bits it computes `round(raw / 2^(F - F2), mode)`,
  which always fits.
- **Intermediates**: the product `|a * b| <= 2^62` and the shifted numerator
  `|a << F| <= 2^61` are held in `i64`. No 128-bit arithmetic. In
  `checked_div_to` the scaled numerator is formed with a checked multiplication
  (it may be exactly `i64::MIN`; beyond that the result is `None`), and a scaled
  divisor is at most `2^61` in magnitude.
- **Cost**: every division by `2^k` is a shift and a mask (`shr_round`); only
  `checked_div`, `checked_div_to`, their `saturating_` forms and
  `checked_div_int` perform a 64-bit division.
- **Constants**: `ZERO`, `ONE` (`2^F` fits in `i32` for every allowed `F`),
  `MIN`, `MAX`.

- **`checked_sqrt`** returns the true root rounded once. A root is never
  half-way between two values, so the three nearest modes agree. The derivation
  is in [The square root](../math/sqrt.md), which also lists its tests and
  harnesses.

- **`checked_lerp`** and **`checked_interp`** return the exact interpolated
  value rounded once; the mode applies to the value, not to the step. The result
  lies between the two ends or table values, so it always fits. `xs` must be
  strictly increasing. Derivation in
  [Linear interpolation](../math/interpolation.md).

- **`checked_recip`** and **`checked_hypot`** return the true value rounded
  once. The hypotenuse forms the sum of squares exactly in an unsigned 64-bit
  integer: no intermediate overflow and no loss for small values. Derivation in
  [Reciprocal and hypotenuse](../math/recip-hypot.md).

- **`checked_exp`**, **`checked_exp2`** and **`checked_exp10`** are faithful,
  not correctly rounded: a nearest mode is within `1/2 + 2^-25` of a step of the
  true value; `Floor` and `Trunc` never exceed it and `Ceil` is never below it,
  within `1 + 2^-24` of a step. A directed mode may therefore return the next
  value outward when the true value is within `2^-24` of a representable one.
  The exact points (`e^0`, the representable integer powers of two and of ten)
  are exact in every mode, and `checked_exp2` of any integer is correctly
  rounded. Derivation and measured error in [The exponentials](../math/exp.md).

- **`checked_ln`**, **`checked_log2`** and **`checked_log10`** are faithful: a
  nearest mode is within `1/2 + 2^-26` of a step of the true value; `Floor` is
  never above it and `Ceil` never below it, within `1 + 2^-25` of a step;
  `Trunc` is `Floor` for a positive result and `Ceil` for a negative one, and
  never of the opposite sign. The precise bound is `2^-56 * 2^F` of a step in
  place of `2^-26`. For `F <= 16` a shorter kernel is used, since such a format
  needs fewer bits of the logarithm: its bound is `2^-35 * 2^F` of a step, at
  most `2^-19`, in place of `2^-26`, and it costs about 40% less. Zero and the
  negative values give `None`, and so does a logarithm that is not a value of
  the format. `ln 1`, `log2` of a power of two and `log10` of a power of ten are
  exact in every mode. Derivation and measured error in
  [The logarithms](../math/log.md).

- **`checked_powi`** computes `x^n` for an integer `n` of either sign. `x^0` is
  one (for zero too), and zero to a negative power is `None`. With `x = p / q`
  in lowest terms, the result is correctly rounded when `p^|n|` and `q^|n|` are
  below `2^33`, and whenever the exact result is a value of the format or
  halfway between two: an exact result is exact in every mode. Elsewhere it is
  faithful, with the bound of the exponentials: a nearest mode within
  `1/2 + 2^-25` of a step, `Floor` never above the true value and `Ceil` never
  below it, within `1 + 2^-24` of a step. Derivation in
  [Powers](../math/pow.md).
- **`checked_pow`** computes `x^y` for an exponent of the same format. An
  exponent that is an integer gives the result of `checked_powi`. Otherwise zero
  to a positive power is zero and to a negative one `None`, a negative `x` gives
  `None`, and one to any power is one. With `y = n / b` in lowest terms, the
  result is rational only when `x = (s / t)^b`; it is then correctly rounded
  when `s^|n|` and `t^|n|` are below `2^33`, and whenever it is a value of the
  format or halfway between two (`4^0.5 = 2` in every mode). Elsewhere it is
  faithful, with the bound of `checked_powi`. A directed mode can return the
  next value outward when the true result is within the error allowance of a
  representable value; for a square root, `checked_sqrt` is correctly rounded.
  Derivation in [Powers](../math/pow.md#a-fractional-exponent).
- **`sin`** and **`cos`** take an angle in radians and return a value, not an
  `Option`. The result is faithful: a nearest mode within `1/2 + 2^-25` of a
  step, `Floor` never above the true value and `Ceil` never below it, within
  `1 + 2^-24` of a step. For `F <= 16` a shorter kernel is used, since such a
  format needs fewer bits of the result: its bounds are `1/2 + 2^-19` and
  `1 + 2^-18` of a step, and it costs about a third less. `sin(0) = 0` and
  `cos(0) = 1` in every mode; no other result is representable. No result is
  above one in magnitude, the sine is never above its argument in magnitude, and
  the sign is never the opposite of the true one. The results beside zero are
  correctly rounded. A directed mode can return the next value outward when the
  true result is within the error allowance of a representable value. Derivation
  in [Sine and cosine](../math/trig.md).
- **`sin_cos`** returns the two values of `sin` and `cos`, bit for bit, from one
  reduction of the angle: use it when both are needed.
- **`sin_turns`**, **`cos_turns`** and **`sin_cos_turns`** take the angle in
  turns: one is a full turn. The angle is reduced exactly, without `pi`: a whole
  number of turns changes nothing, and a whole number of quarter turns gives 0,
  1 or -1 in every mode. Every other result is faithful, with the bound of
  `sin`, has no representable value, is never above one in magnitude and never
  of the wrong sign. Derivation in
  [Sine and cosine](../math/trig.md#angles-in-turns).
- **`checked_atan2`** is called on the ordinate with the abscissa as argument,
  as `atan2(y, x)`, and returns the angle of the point `(x, y)` in `(-pi, pi]`,
  with the sign of `y`; on the negative `x` axis it is `pi`. It is `None` for
  the origin, and when the value selected by the mode is outside the format:
  beyond 2 radians in `Fx32<30>`, the only format that does not hold `pi`
  besides its counterpart of the other type. On the positive `x` axis the result
  is zero in every mode; no other result is representable. Elsewhere it is
  faithful: a nearest mode within `1/2 + 2^-25` of a step, `Floor` never above
  the true value and `Ceil` never below it, within `1 + 2^-24` of a step (the
  derived bound is `2^-34`; for `F <= 16` a shorter kernel is used, which costs
  about a third, and its derived bound is `2^-26`). The result depends on the
  quotient and the quadrant only: a common factor of the two coordinates does
  not change it. **`atan`** is the angle of the point `(1, self)`; it always
  fits, and its magnitude is never above that of `self`. The arctangent of a few
  raw steps `k` is correctly rounded: `k`, or `k - 1` in the modes that round
  toward zero. Derivation in [The arctangent](../math/atan.md).
- **`checked_atan2_turns`** and **`atan_turns`** give the same angles in turns:
  one is a full turn, and the result lies in `(-1/2, 1/2]`, so it always fits
  and only the origin gives `None`. On an axis or a diagonal the angle is a
  whole number of eighths of a turn and the result is that value rounded once
  per mode, correctly, ties included. Every other result is faithful, with the
  bound of `checked_atan2`, and is not representable. See
  [The angle in turns](../math/atan.md#the-angle-in-turns).
- **`checked_to_degrees`** and **`to_radians`** multiply the raw integer by
  `180 / pi` and by `pi / 180`; the scale plays no part. The result is correctly
  rounded for every input: the exact product rounded once per the mode. The
  factor is irrational, so the product of a non-zero angle is never a value of
  the format nor a tie: `Floor` and `Ceil` differ by one step, and the three
  nearest modes agree. The conversions are odd, with `Floor` and `Ceil`
  exchanged for the opposite angle. Derivation in
  [Degrees and radians](../math/angles.md).

## Checked by

- Harnesses `fx_add_sub_total`, `fx32_sign_ordering` (the sign helpers, the
  distance and the mean, every pair and mode), `fx24_dot_value` (the dot product
  of two pairs on every `i32`), `fx24_mul_add_value` (one rounding, of the exact
  sum: every triple of `i32`), `fx24_mul_total` (result between the floor of the
  exact product and the next value, clamped), `fx24_checked_mul_consistent`,
  `fx24_div_total`, `fx24_from_int_exact`, `fx24_round_to_int_bound`,
  `dec32_euclid_range` and `dec32_euclid_identity` (the Euclidean division works
  on the raw integers, so the decimal harness stands for both types),
  `fx32_fract_exact`, `fx_rescale_16_24`, `fx_mul_to_16_24_16_total`,
  `fx_mul_to_0_0_24_exact` (both forms, widening path),
  `fx_checked_mul_to_16_24_16`, `fx24_mul_int_exact`, `fx24_div_int_total`,
  `fx_div_to_total`, `fx_saturating_div_total` (every `i32` pair: no panic,
  `None` exactly on a zero divisor), `fx_saturating_div_clamps` (every 8-bit
  pair: the clamped quotient equals the checked one where there is one, and is
  otherwise the end on the side of the sign).
- Limit: for `checked_div`, `checked_div_to` and their `saturating_` forms, Kani
  proves the absence of panic and the zero divisor case only (`fx24_div_total`,
  `fx_div_to_total`). Its rounding and its range check are established by the
  unit, oracle, grid and exhaustive tests.
- Unit tests in `src/fx.rs` (known values, ties, every edge of the range;
  `saturating_div_clamps` for the sign combinations on each way out of range).
- `display`: harness `fx_display_bound` (every `i32`: error bound per mode into
  nine digits, exact when the digits cover the bits), unit test
  `display_rounds_once` in `src/text.rs`, oracle tests `fx_display_*` (the
  rounded integer, the shape of the text, and reading it back as a `Dec32`),
  grid test `grid_fx_display` (every `F` with every `DIGITS`, 310 pairs), and a
  `compile_fail` doctest for `DIGITS = 10`. The flags: unit test
  `fx_display_flags`, the same oracle and grid tests, the exhaustive test
  `display_flags_short_texts`, and the harnesses of the decimal type.
- `Debug`: unit test `debug_of_a_binary_value_is_the_type_and_the_raw_integer`
  in `src/debug.rs`, and the harness, oracle and grid tests listed for
  [`Dec32`](dec.md).
- `parse`: harnesses `fx_parse_total` (every text of up to four bytes and every
  mode: no panic, and `Fx32<16>` and `Fx64<16>` give the same value or the same
  error) and `scale_fraction_exact` (every fraction of three digits: the integer
  part of its product by `2^24`, and by `2^40` on 64 bits, and the comparison of
  the rest with a half, against the exact division by 1000); unit tests in
  `src/parse.rs` (`parse_rounds_once` with one column per mode,
  `parse_is_exact_when_the_text_is_a_binary_fraction`, `parse_range`,
  `quarters_compare_with_a_half`, `scale_fraction_multiplies_exactly`); oracle
  tests `fx_parse_*` (random texts of up to forty fractional digits, and texts
  built at and next to a tie, against the rounding of an exact integer quotient
  computed without a width limit) and `fx_parse_reads_display_back`; grid test
  `grid_fx_parse` (every `F`); exhaustive test `fx_parse_short_texts` (every
  text of up to six characters of an eight-character alphabet, 299,593 texts,
  every mode); `compile_fail` doctest for `F = 31`.
- `FxDisplay::checked_text`: harnesses `text_bytes_wide_total` and
  `text_bytes_value`, the unit tests of `src/buffer.rs`, oracle tests
  `text_bytes_*::fx_display`, grid test `grid_text_bytes` (every `F` with every
  `DIGITS`, in two modes), exhaustive test `text_bytes_small_values`, the link
  check `checks/no-fmt/check.sh`.
- Oracle tests `mul`, `checked_mul`, `div`, `fx_from_int`, `fx_round_to_int`,
  `fx_fract`, `fx_add_sub`, `fx_rescale_*`, `mul_to_*`, `div_to_*` (checked and
  clamped), `div_same_*` (`checked_div` and `saturating_div`), `fx_mul_int`,
  `fx_div_int`, `fx_euclid`.
- Grid tests `grid_fx_ops` (every `F`), `grid_fx_rescale`, `grid_mul_to` and
  `grid_div_to` (252 format triples each; `grid_div_to` checks the checked and
  the clamped quotient).
- Exhaustive tests `fx4_mul_div_window`, `fx8_rounding_window`.
- `compile_fail` doctests: `Fx32::<31>` cannot be built by `from_raw`,
  `checked_from_int`, `checked_rescale`, `saturating_mul_to`, `checked_mul_to`,
  `checked_div_to` or `saturating_div_to`.
- `checked_sqrt`: harnesses `fx8_sqrt_correctly_rounded` and `sqrt_total`, unit
  test `sqrt_known_values`, oracle tests `sqrt_*`, grid test `grid_sqrt`,
  exhaustive tests `sqrt_small_raws` and `sqrt_top_of_range`.
- `checked_lerp`, `checked_interp`: harnesses `interp_round_spec_8`,
  `lerp_total`, `interp_total`; unit tests `lerp_known_values`,
  `interp_known_values`; oracle tests `lerp_*`, `fx_interp`,
  `interp_never_panics`; grid tests `grid_lerp`, `grid_interp`; exhaustive tests
  `lerp_small_window`, `interp_small_tables`.
- `checked_recip`, `checked_hypot`: harnesses `recip_total`,
  `hypot_correctly_rounded_8`, `hypot_total`; unit tests `recip_known_values`,
  `hypot_known_values`; oracle tests `rh_*`; grid tests `grid_recip`,
  `grid_hypot`; exhaustive tests `recip_small_raws`, `hypot_small_raws`.
- `checked_exp`, `checked_exp2`, `checked_exp10`: harnesses `exp_total`,
  `exp_exact_points`, `wide_matches_u128`, `wide_shr_round_spec`; unit tests
  `exp_known_values` and those of `src/exp.rs` and `src/wide.rs`; oracle tests
  `exp_*`; grid test `grid_exp`; exhaustive test `exp_whole_window`.
- The saturating forms of the operations that fail on an overflow only
  (`saturating_from_int`, `saturating_mul_int`, `saturating_sum`,
  `saturating_rescale`, `saturating_hypot`, `saturating_exp`, `saturating_exp2`,
  `saturating_exp10`): harnesses `saturating_overflow_total`,
  `saturating_mul_int_total` (the exact wide result clamped, for every input);
  unit test `saturating_forms_clamp_on_the_side_of_the_true_result`; oracle
  tests of `tests/oracle_saturating.rs`; grid tests of
  `tests/grid_saturating.rs`. The hypotenuse and the exponentials are compared
  with their checked forms by the tests, not by a harness.
- The saturating forms that keep `None` for an operation without a value
  (`saturating_recip`, `saturating_div_int`, `saturating_div_euclid`,
  `saturating_ln`, `saturating_log2`, `saturating_log10`, `saturating_powi`,
  `saturating_pow`, `saturating_dot`, `saturating_atan2`): harnesses
  `saturating_quotients_small` (the quotients and the reciprocal, for the 8-bit
  raw values and the two ends); unit test
  `saturating_forms_keep_none_for_an_operation_without_a_value`; oracle tests
  `*_domain` and `*_atan2` of `tests/oracle_saturating.rs`; grid tests of the
  same names in `tests/grid_saturating.rs`. The logarithms, the powers and the
  angle are compared with their checked forms by the tests, not by a harness.
- `saturating_interp`: harness `saturating_interp_ends` (a table of two points,
  every value at or outside its ends); unit test
  `saturating_interp_holds_the_table_at_its_ends`; oracle tests `*_interp` of
  `tests/oracle_saturating.rs`; grid tests of the same names in
  `tests/grid_saturating.rs`.
- `checked_ln`, `checked_log2`, `checked_log10`: harnesses `log_kernel_total`,
  `log_short_kernel_total`, `log_round_total`, `log_exact_points`,
  `log_of_non_positive_is_none`; unit tests `log_known_values`,
  `log2_directed_modes_step_outward_by_chance` and those of `src/log.rs`; oracle
  tests `log_*` (`log_short_kernel_boundaries` for the short kernel); grid test
  `grid_log`; exhaustive test `log_small_arguments`.
- `checked_powi`: harnesses `powi_trivial`, `powi_small_total`, `pow_log_total`,
  `wide_mul_shr94_total`, `wide_mul_shr94_small_limbs`,
  `pow_u64_small_exponents`, `pow_exponent_total`, `pow_round_total`; unit tests
  `powi_known_values` and those of `src/pow.rs`; oracle tests `powi_*`; grid
  test `grid_powi`; exhaustive test `powi_small_arguments`.
- `checked_pow`: harnesses `pow_of_zero`, `pow_of_zero_dec`, `pow_root_small`,
  `pow_root_square_total`, `pow_root_large_index`, `pow_even_power_residue`,
  `pow_scale_root`, `pow_lowest`, `pow_reduced`, `wide_mul_shr_total`, and those
  of `checked_powi` for the shared stages; unit tests `pow_known_values` and
  those of `src/pow.rs`; oracle tests `pow_*`; grid test `grid_pow`; exhaustive
  test `pow_small_arguments`.
- `sin`, `cos`: harnesses `trig_poly_total`, `trig_reduce_total`,
  `trig_magnitude_total`, `trig_zero`, `trig_small_total`, and for the short
  kernel `trig_high3_total`, `trig_poly_short_total`,
  `trig_magnitude_short_total`; unit tests `trig_known_values` and those of
  `src/trig.rs`; oracle tests `trig_*` (`trig_short_kernel_boundaries` for the
  arguments beside a boundary of the short kernel); grid test `grid_trig`;
  exhaustive test `trig_small_arguments`.
- `sin_cos`, `sin_turns`, `cos_turns`, `sin_cos_turns`: harnesses
  `turns_fx_reduce_total`, `turns_dec_reduce_total`, `turns_quarters_exact`,
  `turns_small_total`; unit tests of `src/trig.rs` (`inverse_powers_of_ten`,
  `binary_turns_reduce_exactly`, `decimal_turns_reduce_within_the_bound`,
  `quarter_turns_are_exact`, `turns_round_once_in_every_mode`,
  `the_pair_is_the_two_calls`); oracle tests `turns_*`; grid test `grid_turns`.
- `checked_atan2`, `atan`: harnesses `atan2_fixed_cases`, `atan_angle_small`,
  `atan_quotient7_total`, `atan_quotient7_small`, `atan_short_small`; unit tests
  `atan2_known_values`, `atan2_modes_beside_a_boundary` and those of
  `src/atan.rs`; oracle tests `atan_*`; grid test `grid_atan`; exhaustive test
  `atan2_small_arguments`.
- `checked_atan2_turns`, `atan_turns`: harnesses `atan_turns_eighths_total`,
  `atan_turns_fixed_cases`, `atan_turns_small`, `atan_turns_short_small`; unit
  tests of `src/atan.rs` (`inverse_of_a_turn`,
  `eighths_of_the_eight_directions`, `turns_of_the_origin`,
  `turns_on_the_eight_directions_round_once`, `turns_round_once_in_every_mode`);
  oracle tests `atan_turns_*`; grid test `grid_atan_turns`.
- `checked_to_degrees`, `saturating_to_degrees`, `to_radians`: harnesses
  `angle_total`, `angle_small`; unit tests of `src/angle.rs` (the factors
  recomputed by the reference, the rounding table with one column per mode, the
  products closest to a tie, the ends of the range); `just consts-check` for the
  margins; oracle tests `angle_*`; grid test `grid_angle`.
