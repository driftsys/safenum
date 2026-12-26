# Dec32\<D\>

`value = raw * 10^-D`, `raw: i32`, `D <= 9`. A larger `D` is a build error as
soon as a value is constructed (`from_raw`, a constant, `default`, `parse`, or a
conversion); the check runs when code is generated, so `cargo check` alone does
not report it. `Dec32::<D>::SCALE` is `10^D`, resolved at compile time.

`Debug` names the type with its digits and writes the exact value:
`Dec32<2>(12.34)`. It has the form of a tuple struct: `{:#?}` spreads it over
three lines, and the flags reach the value as they reach a field. A failed
assertion then shows the number, not an integer to divide. (Up to 0.2 the
derived form was `Dec32(1234)`.)

| Operation                                                                 | Result                                                                                                                                                             | Fails / saturates when                                                                                             |
| ------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------ | ------------------------------------------------------------------------------------------------------------------ |
| `from_raw`, `raw`                                                         | the raw integer, unchanged                                                                                                                                         | never                                                                                                              |
| `checked_from_int(int)`                                                   | the decimal equal to `int`                                                                                                                                         | `None` if `int * 10^D` does not fit in `i32`                                                                       |
| `saturating_from_int(int)`                                                | the same with `sat`                                                                                                                                                | never                                                                                                              |
| `checked_sum(&xs)`                                                        | `fit(xs[0] + xs[1] + ...)`, exact; zero for an empty slice                                                                                                         | `None` if the total does not fit; never for a partial sum                                                          |
| `saturating_sum(&xs)`                                                     | `sat` of the same exact total                                                                                                                                      | never                                                                                                              |
| `checked_dot(&xs, &ys, mode)`                                             | `fit(round((xs[0] * ys[0] + xs[1] * ys[1] + ...) / 10^D, mode))`: one rounding, of the exact total                                                                 | `None` if the lengths differ or the rounded total does not fit                                                     |
| `saturating_dot(&xs, &ys, mode)`                                          | the same with `sat`                                                                                                                                                | `None` if the lengths differ, only                                                                                 |
| `checked_add`, `checked_sub`                                              | exact sum or difference                                                                                                                                            | `None` if it does not fit in `i32`                                                                                 |
| `saturating_add`, `saturating_sub`                                        | exact, clamped to `[MIN, MAX]`                                                                                                                                     | clamps                                                                                                             |
| `checked_neg`, `checked_abs`                                              | exact                                                                                                                                                              | `None` for `Dec32::MIN`                                                                                            |
| `signum()`, `is_zero()`, `is_negative()`                                  | the sign as the integer `-1`, `0` or `1`; the two tests                                                                                                            | never                                                                                                              |
| `saturating_neg()`, `saturating_abs()`                                    | exact, clamped                                                                                                                                                     | `MAX` for `MIN`                                                                                                    |
| `checked_abs_diff(rhs)`, `saturating_abs_diff(rhs)`                       | the exact distance between the two values                                                                                                                          | `None`, or `MAX`, if the distance exceeds `MAX`                                                                    |
| `midpoint(rhs, mode)`                                                     | `round((a + b) / 2, mode)`, without forming the sum                                                                                                                | never; the result lies between the operands                                                                        |
| `==`, `<`, `cmp`                                                          | order of the values (same `D` only, by the type)                                                                                                                   | never                                                                                                              |
| `checked_mul_add(b, c, mode)`                                             | `fit(round((a * b + c * 10^D) / 10^D, mode))`: product and sum exact, one rounding, of the sum                                                                     | `None` if the rounded sum does not fit                                                                             |
| `saturating_mul_add(b, c, mode)`                                          | the same with `sat`                                                                                                                                                | never                                                                                                              |
| `checked_mul_int(k)`                                                      | exact product with the integer `k`                                                                                                                                 | `None` if it does not fit in `i32`                                                                                 |
| `saturating_mul_int(k)`                                                   | the same with `sat`                                                                                                                                                | never                                                                                                              |
| `checked_div_int(k, mode)`                                                | `round(raw / k, mode)`                                                                                                                                             | `None` if `k == 0`, or for `MIN / -1`                                                                              |
| `saturating_div_int(k, mode)`                                             | the same, `MAX` for `MIN / -1`                                                                                                                                     | `None` if `k == 0`, only                                                                                           |
| `checked_div_euclid(b)`                                                   | the integer `q` of `a = q * b + r`, `0 <= r < abs(b)`, as an `i32`                                                                                                 | `None` for `b == 0` and for `MIN` by the value of raw `-1`                                                         |
| `saturating_div_euclid(b)`                                                | the same, `i32::MAX` for `MIN / -ULP`                                                                                                                              | `None` for a zero divisor, only                                                                                    |
| `checked_rem_euclid(b)`                                                   | that `r`, exact, at the scale of the operands                                                                                                                      | `None` for `b == 0`                                                                                                |
| `checked_mul(rhs, mode)`                                                  | `round(a * b / 10^D, mode)`                                                                                                                                        | `None` if it does not fit in `i32`                                                                                 |
| `saturating_mul(rhs, mode)`                                               | `sat(round(a * b / 10^D, mode))`                                                                                                                                   | clamps to `[MIN, MAX]`                                                                                             |
| `checked_mul_to::<D2, OUT>(b, m)`                                         | product of `Dec32<D>` and `Dec32<D2>` in `OUT`                                                                                                                     | `None` if it does not fit in `Dec32<OUT>`                                                                          |
| `saturating_mul_to::<D2, OUT>(b, m)`                                      | the same product, clamped                                                                                                                                          | never                                                                                                              |
| `checked_div_to::<D2, OUT>(b, m)`                                         | quotient of `Dec32<D>` by `Dec32<D2>` in `OUT`                                                                                                                     | `None` if `b == 0` or the quotient does not fit                                                                    |
| `saturating_div_to::<D2, OUT>(b, m)`                                      | the same quotient, clamped                                                                                                                                         | `None` if `b` is zero, only                                                                                        |
| `checked_div(rhs, mode)`                                                  | `round(a * 10^D / b, mode)`                                                                                                                                        | `None` if `b == 0` or the quotient does not fit                                                                    |
| `saturating_div(rhs, mode)`                                               | `sat(round(a * 10^D / b, mode))`                                                                                                                                   | `None` if `rhs` is zero, only                                                                                      |
| `checked_sqrt(mode)`                                                      | `round(sqrt(raw * 10^D), mode)`, correctly rounded                                                                                                                 | `None` for a negative value only                                                                                   |
| `checked_recip(mode)`                                                     | `round(10^(2D) / raw, mode)`, correctly rounded                                                                                                                    | `None` for zero, or if the result does not fit                                                                     |
| `saturating_recip(mode)`                                                  | the same with `sat`                                                                                                                                                | `None` for zero, only                                                                                              |
| `checked_hypot(rhs, mode)`                                                | `round(sqrt(a^2 + b^2), mode)` on raw values, correctly rounded                                                                                                    | `None` if the rounded result does not fit                                                                          |
| `saturating_hypot(rhs, mode)`                                             | the same, `MAX` where the rounded length does not fit                                                                                                              | never                                                                                                              |
| `checked_exp(mode)`                                                       | `e^x * 10^D`, faithful (error bound `2^-25` of a step)                                                                                                             | `None` if the result does not fit                                                                                  |
| `checked_exp2(mode)`                                                      | `2^x * 10^D`, faithful; exact power rounded once for an integer `x`                                                                                                | `None` if the result does not fit                                                                                  |
| `checked_exp10(mode)`                                                     | `10^x * 10^D`, faithful; exact for an integer `x >= -D`                                                                                                            | `None` if the result does not fit                                                                                  |
| `saturating_exp(mode)`, `saturating_exp2(mode)`, `saturating_exp10(mode)` | the three exponentials, `MAX` where the result does not fit                                                                                                        | never                                                                                                              |
| `checked_ln(mode)`                                                        | `ln(x) * 10^D`, faithful (error bound `2^-26` of a step, `2^-19` for `D <= 4`)                                                                                     | `None` for zero or a negative value, or if the result does not fit                                                 |
| `checked_log2(mode)`                                                      | `log2(x) * 10^D`, faithful; exact for a power of two                                                                                                               | `None` for zero or a negative value, or if the result does not fit                                                 |
| `checked_log10(mode)`                                                     | `log10(x) * 10^D`, faithful; exact for a power of ten                                                                                                              | `None` for zero or a negative value, or if the result does not fit                                                 |
| `saturating_ln(mode)`, `saturating_log2(mode)`, `saturating_log10(mode)`  | the three logarithms, `MIN` where the result does not fit (a value close to zero)                                                                                  | `None` for zero or a negative value, only                                                                          |
| `checked_powi(n, mode)`                                                   | `x^n` for an integer `n`; exact when the result is a small fraction, faithful otherwise                                                                            | `None` if the result does not fit, and for zero to a negative power                                                |
| `saturating_powi(n, mode)`                                                | the same, `MIN` for an odd power of a negative value that does not fit, `MAX` for any other that does not                                                          | `None` for zero to a negative power, only                                                                          |
| `checked_pow(exp, mode)`                                                  | `x^y` for an exponent of the same format; an integer exponent gives `checked_powi`; exact for a rational result of small terms, faithful otherwise                 | `None` if the result does not fit, for zero to a negative power, and for a negative `x` with a fractional exponent |
| `saturating_pow(exp, mode)`                                               | the same, clamped as `saturating_powi`                                                                                                                             | `None` for zero to a negative power and for a negative base with an exponent that is not an integer, only          |
| `sin(mode)`, `cos(mode)`                                                  | `sin(x) * 10^D` and `cos(x) * 10^D` for an angle in radians, faithful; `sin(0) = 0` and `cos(0) = 1` exactly; never above one in magnitude                         | never: the result always fits                                                                                      |
| `sin_cos(mode)`                                                           | the pair `(sin, cos)` from one reduction of the angle: the two values of `sin` and `cos`                                                                           | never                                                                                                              |
| `sin_turns(mode)`, `cos_turns(mode)`                                      | `sin(2 pi x) * 10^D` and `cos(2 pi x) * 10^D` for an angle in turns, faithful; 0, 1 or -1 exactly at a whole number of quarter turns; never above one in magnitude | never: the result always fits                                                                                      |
| `sin_cos_turns(mode)`                                                     | the pair `(sin_turns, cos_turns)` from one reduction                                                                                                               | never                                                                                                              |
| `checked_atan2(x, mode)`                                                  | the angle of the point `(x, self)` in radians, in `(-pi, pi]`, times `10^D`, faithful; zero exactly on the positive `x` axis                                       | `None` for `x = self = 0`, and if the result does not fit (only in `Dec32<9>`)                                     |
| `saturating_atan2(x, mode)`                                               | the same, `MIN` or `MAX` on the side of the angle where it does not fit                                                                                            | `None` when both are zero, only                                                                                    |
| `atan(mode)`                                                              | `atan(x) * 10^D`, faithful; `atan(0) = 0` exactly; never above its argument in magnitude                                                                           | never: the result always fits                                                                                      |
| `checked_atan2_turns(x, mode)`                                            | the angle of the point `(x, self)` in turns, in `(-1/2, 1/2]`, times `10^D`: faithful, and the eighths of a turn rounded once on the axes and the diagonals        | `None` for `self = x = 0` only                                                                                     |
| `atan_turns(mode)`                                                        | `atan(x) / (2 pi) * 10^D`, in `(-1/4, 1/4)`, faithful; `atan_turns(0) = 0`                                                                                         | never                                                                                                              |
| `checked_to_degrees(mode)`                                                | `fit(round(raw * 180 / pi, mode))`: radians to degrees, correctly rounded                                                                                          | `None` if it does not fit in `i32` (the result is about 57.3 times the input)                                      |
| `saturating_to_degrees(mode)`                                             | the same with `sat`                                                                                                                                                | never                                                                                                              |
| `to_radians(mode)`                                                        | `round(raw * pi / 180, mode)`: degrees to radians, correctly rounded                                                                                               | never: the result is smaller than the input                                                                        |
| `checked_lerp(to, t, mode)`                                               | `round(a + (b - a) * t / 10^T, mode)`, `t` a `Dec32<T>`                                                                                                            | `None` if `t` is outside `[0, 1]`                                                                                  |
| `checked_interp(&xs, &ys, mode)`                                          | piecewise-linear table value at `self`, rounded once                                                                                                               | `None` outside the table, or for an empty or mismatched table                                                      |
| `saturating_interp(&xs, &ys, mode)`                                       | the same with the table held at its ends: the first value below the first point, the last value above the last point                                               | `None` for an empty or mismatched table, only                                                                      |
| `round_to_int(mode)`                                                      | `round(raw / 10^D, mode)` as `i32`                                                                                                                                 | never: the magnitude cannot exceed that of `raw`                                                                   |
| `fract()`                                                                 | `raw mod 10^D` of the sign of the value: the value less its integer part towards zero, exact                                                                       |                                                                                                                    |
| `checked_rescale::<D2>(mode)`                                             | same value with `D2` digits                                                                                                                                        | `None` if `D2 > D` and the result does not fit                                                                     |
| `saturating_rescale::<D2>(mode)`                                          | the same, clamped to the range of the new format                                                                                                                   | never                                                                                                              |
| `Display`                                                                 | sign, integer part, exactly `D` fraction digits                                                                                                                    | never                                                                                                              |
| `checked_text(&mut buf)` (a `const fn`)                                   | the bytes of the `Display` text, written at the start of `buf` without `core::fmt`                                                                                 | `None` if `buf` is shorter than the text; never with `TEXT_LEN` bytes                                              |
| `parse(text)`, `FromStr`                                                  | the value written by `text`, exactly                                                                                                                               | `Err(ParseDecError)`, see below                                                                                    |

`midpoint` is exact when the raw sum is even. When it is odd the mean is half a
raw step from two values, so the error is exactly half a step and `mode` picks
the side: it is a tie, which the three nearest modes settle differently. Cost: a
few instructions, with no multiplication or division. `signum` returns an
integer so that `checked_mul_int` applies it exactly.

Addition, subtraction, comparison, `checked_mul_int`, and `checked_rescale` to
more digits are exact: there is no rounding inside them.

- **`checked_mul_add`** computes `a * b + c` with one rounding: the product
  keeps all its digits, `c` is added exactly, and the sum is rounded. Its error
  is that of `checked_mul`. Against `checked_mul` then `checked_add` it differs
  in two ways: the mode applies to the sum (`Trunc` goes towards zero of the
  result, and a tie is a tie of the result), and a product outside the range is
  not refused when the sum is inside. `saturating_mul_add` clamps the rounded
  sum.
- **`checked_div_int`** errs by less than one raw step for the directed modes,
  and by at most half a raw step for the nearest modes.
- **`checked_div_to`** computes `fit(round(a * 10^(OUT + D2 - D) / b, mode))`:
  the exact quotient of the two values, rounded once into `OUT` digits. It never
  passes through binary. When the exponent is negative the divisor is scaled
  instead (`|b * 10^9| < 2^61`), so nothing is rounded before the division. If
  the scaled numerator leaves `i64` the quotient is at least `2^32` in magnitude
  and the result is `None`. Error when `Some`: directed modes less than
  `10^-OUT`, nearest modes at most half of it. `checked_div` is the case
  `D2 = OUT = D`. Cost: one 64-bit division.
- **`checked_mul_to`** computes `fit(round(a * b * 10^(OUT - D - D2), mode))`.
  The product `a * b` is exact in `i64` (`|a * b| <= 2^62`) and is rounded once.
  When `OUT >= D + D2` the result is exact and `mode` is unused. Otherwise the
  error is below `10^-OUT` for the directed modes and at most `0.5 * 10^-OUT`
  for the nearest modes. The result format is given by the binding
  (`let tax: Option<Dec32<2>> = price.checked_mul_to(rate, mode)`).
- **`checked_mul`** and **`saturating_mul`** are the product at one scale: the
  case `D2 = OUT = D` of `checked_mul_to`, with the same single rounding and the
  same error. They take no type annotation, since the result has the format of
  the operands. `saturating_mul` clamps where `checked_mul` returns `None`.
  Cost: one division of the 64-bit product by the constant `10^D`.
- **`checked_rescale`** to fewer digits computes
  `round(raw / 10^(D - D2), mode)` and always fits. To more digits it multiplies
  by `10^(D2 - D)` and ignores `mode`.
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
- **`round_to_int`** is the display rounding. The mode is the caller's
  regulatory choice and is never implied.
- **`fract`** is the exact fractional part, with the convention of `f64::fract`:
  it has the sign of the value, so `-12.34` gives `-0.34`, and
  `round_to_int(Trunc) + fract()` is the value. It takes no mode and never
  fails: its magnitude is below 1. For the part above the floor instead, add
  `ONE` to a negative result.
- **`Display`** writes exact text such as `-12.34`, `0.05`, or `7` for `D = 0`.
  The flags that do not change the value are honoured as `core::fmt` honours
  them for an integer:

  | Flag              | Example on -12.34 | Text                     |
  | ----------------- | ----------------- | ------------------------ |
  | none              | `{}`              | `-12.34`                 |
  | width             | `{:9}`, `{:>9}`   | `___-12.34`              |
  | alignment         | `{:<9}`, `{:^9}`  | `-12.34___`, `_-12.34__` |
  | fill              | `{:*>9}`          | `***-12.34`              |
  | zero padding      | `{:09}`           | `-00012.34`              |
  | `+` (on 0.05)     | `{:+}`            | `+0.05`                  |
  | longer precision  | `{:.4}`           | `-12.3400`               |
  | shorter precision | `{:.1}`           | `-12.34`                 |

  In this table `_` stands for a space, the default fill.

  A number goes to the right when no alignment is asked. The `0` flag puts the
  zeros between the sign and the digits and overrides the fill and the
  alignment. A centred text has the odd unit of fill after it. A width smaller
  than the text cuts nothing.

  **A precision never rounds**, because `Display` has no rounding mode: one
  above `D` adds zeros (and the point, for `D = 0`), one below `D` is ignored.
  To print fewer digits, round first with `checked_rescale`, which takes the
  mode; for a binary value, `Fx32::display` takes the digits and the mode.

  The text written without flags is unchanged, and is the one `parse` reads
  back. No allocation: the characters go to the formatter one part at a time.
- **`checked_text`** writes the text of `Display` without flags (`{}`: no width,
  fill, sign or precision) into a byte buffer the caller supplies, and returns
  the written part, in ASCII. It uses integer arithmetic only: a program that
  calls it and not `Display` does not link `core::fmt`, and it is a `const fn`,
  so the text of a constant can be written by the compiler. `None` when the
  buffer is shorter than this value's text; nothing is then written, and nothing
  is ever written after the text. The constant `TEXT_LEN` is the length of the
  longest text of the type, 11 bytes for `D = 0` and 12 otherwise: a buffer of
  that length is never refused. Cost: one 32-bit division by ten per character.
- **`parse`** reads `-?digits(.digits)?` with one to `D` fractional digits (none
  for `D = 0`), padding missing digits with zeros. It never rounds: `Invalid`
  for any other syntax (`+`, spaces, exponent, empty parts), `TooManyDigits` for
  more than `D` fractional digits, even zeros, `OutOfRange` for a well-formed
  text outside the range, checked in that order. `parse(x.to_string()) == Ok(x)`
  for every value. Leading zeros and a negative zero are accepted (`007.5`,
  `-0`), so the converse does not hold: `Display` writes one canonical text per
  value. It is a `const fn`, so a threshold can be written as text in a
  constant; `FromStr` is the same function.
- **Constants**: `ZERO`, `ONE` (`10^D` fits in `i32` for every allowed `D`),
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
  never of the opposite sign. The precise bound is `2^-56 * 10^D` of a step in
  place of `2^-26`. For `D <= 4` a shorter kernel is used, since such a format
  needs fewer bits of the logarithm: its bound is `2^-35 * 10^D` of a step, at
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
  `1 + 2^-24` of a step. For `D <= 4` a shorter kernel is used, since such a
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
  beyond 2.147483647 radians in `Dec32<9>`, the only format that does not hold
  `pi` besides its counterpart of the other type. On the positive `x` axis the
  result is zero in every mode; no other result is representable. Elsewhere it
  is faithful: a nearest mode within `1/2 + 2^-25` of a step, `Floor` never
  above the true value and `Ceil` never below it, within `1 + 2^-24` of a step
  (the derived bound is `2^-34`; for `D <= 4` a shorter kernel is used, which
  costs about a third, and its derived bound is `2^-26`). The result depends on
  the quotient and the quadrant only: a common factor of the two coordinates
  does not change it. **`atan`** is the angle of the point `(1, self)`; it
  always fits, and its magnitude is never above that of `self`. The arctangent
  of a few raw steps `k` is correctly rounded: `k`, or `k - 1` in the modes that
  round toward zero. Derivation in [The arctangent](../math/atan.md).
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

- Harnesses `dec_add_sub_total`, `dec32_sign_ordering` (the sign helpers, the
  distance and the mean, every pair and mode), `dec2_round_to_int_bounded`,
  `dec32_fract_exact`, `dec32_euclid_range`, `dec32_euclid_identity`,
  `dec2_mul_add_value`, `dec2_dot_value` (the dot product of two pairs, every
  `i32`), `dec2_from_int_exact`, `dec2_mul_int_exact`, `dec2_div_int_total`,
  `dec_rescale_2_4`, `dec2_mul_to_bound` and `dec2_mul_bound` (error bound per
  mode; the second also the clamped form), `dec_mul_to_0_0_2_exact`,
  `dec_div_to_total` (no panic on either scaling path, `None` on a zero divisor;
  the value of the quotient is established by the tests), `dec2_parse_total` (no
  panic on any text of up to four bytes), `display_field_total` (the fill, the
  zeros and the number make the width exactly, for every length, width, zero
  flag and alignment) and `decimal_len_total` (the number of digits of every
  `u64`, counted by the function of `src/buffer.rs` that the byte buffer uses
  too).
- Unit tests in `src/dec.rs` (known values, every edge of the `i32` range;
  `div_to_rounds_once` and `div_to_range` for the quotient) and, for the text,
  in `src/text.rs` (`display`, `parse_accepts`, `parse_rejects`,
  `parse_reads_display_back`; for the flags, `field_places_the_number`,
  `dec32_flags`, `precision_never_rounds`,
  `without_digits_the_flags_are_those_of_an_integer`, `flags_keep_the_value`).
- `Debug`: harness `type_name_total` (the name written before the value, for
  every `u64` parameter: the name, `<`, the digits, `>`, inside its buffer);
  unit tests `type_name_is_the_name_and_its_parameters`,
  `debug_of_a_decimal_is_the_type_and_the_exact_value`,
  `debug_passes_the_flags_to_the_value` and `debug_of_a_signal_shows_its_values`
  in `src/debug.rs`; oracle tests `debug` of the `Dec32`/`Fx32` pairs (an
  independent reader gets the raw integer back from the plain and the pretty
  text); grid tests `grid_dec_ops`, `grid_fx_ops` and `grid_fx_display` (every
  `D`, every `F`, every `DIGITS`). The panic-freedom check links `{:?}` and
  `{:#?}` of every type. Limit: the harness proves the name, not the text of the
  value, which is the `Display` checked above.
- Oracle tests `dec_add_sub`, `dec_neg_abs_min`, `from_int`, `mul_int`,
  `div_int`, `euclid`, `display`, `round_to_int`, `fract`, `rescale_*`,
  `dec_mul` (one scale, checked and clamped, against the product into a named
  format), `dec_mul_to_*`, `dec_div_to_*`, `div_same_*`, `parse_display`,
  `parse_*` (generated texts against an independent reader), `display_flags` (64
  format specifications with any width and precision, against an independent
  writing with strings).
- Grid tests `grid_dec_ops` (every `D`, including parsing back every displayed
  value, and the flags against the standard library placing the plain text as a
  string), `grid_dec_rescale` (every pair), `grid_dec_mul_to` and
  `grid_dec_div_to` (180 format triples each).
- Exhaustive tests `dec2_rounding_window`, `dec1_mul_window`,
  `parse_short_texts` (every text of up to six characters over an eight
  character alphabet), `display_flags_short_texts` (every value of up to three
  digits, 64 format specifications, every width up to nine and precision up to
  four; with no digit and no precision the reference is the integer of
  `core::fmt`).
- Limit: the harnesses prove the layout of the field and the count of digits,
  not the characters written; those are established by the tests. The
  panic-freedom check links `Display` with each flag. A width or a precision
  passed as an argument (`{:w$}`) above `u16::MAX` panics inside `core::fmt`,
  before this library is called.
- `checked_text`: harnesses `text_bytes_total` (every `u32` magnitude, sign,
  number of digits up to 9 and buffer of up to 13 bytes: no panic, `None`
  exactly when the buffer is too short, the sign, the point and the digits in
  their places, 12 bytes suffice), `text_bytes_wide_total` (the same for the
  64-bit kernel) and `text_bytes_value` (16-bit magnitudes: the digits read back
  as the value; on a full word the digits rest on the tests); unit tests in
  `src/buffer.rs` (`kernel_writes_sign_point_and_digits`,
  `decimal_len_counts_the_digits`, `a_short_buffer_is_refused_and_left_alone`,
  `text_len_is_reached_and_never_passed`, `the_bytes_are_the_display_text`,
  `runs_in_a_const_item`); oracle tests `text_bytes_*` (against a text built
  digit by digit, and against `Display`, with every shorter buffer); grid test
  `grid_text_bytes` (every `D`); exhaustive test `text_bytes_small_values`
  (every 16-bit raw value); the link check `checks/no-fmt/check.sh` (the program
  that calls only `checked_text` holds no symbol of `core::fmt`, and one that
  calls `Display` does).
- `compile_fail` doctests: `Dec32::<10>` cannot be built by `from_raw`,
  `checked_from_int`, `checked_rescale`, `checked_mul_to`, `checked_div_to` or
  `parse`.
- `checked_sqrt`: harnesses `dec2_sqrt_correctly_rounded` and `sqrt_total`, unit
  test `sqrt_known_values`, oracle tests `sqrt_*`, grid test `grid_sqrt`,
  exhaustive tests `sqrt_small_raws` and `sqrt_top_of_range`.
- `checked_lerp`, `checked_interp`: harnesses `interp_round_spec_8`,
  `lerp_total`, `interp_total`; unit tests `lerp_known_values`,
  `interp_known_values`; oracle tests `lerp_*`, `dec_interp`,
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
- `saturating_mul_to`, `saturating_div_to`, `saturating_div`: harness
  `dec_saturating_to_small` (the 8-bit raw values and the two ends, to fewer
  digits and to more); unit test
  `saturating_product_and_quotient_into_a_format`; oracle tests `dec32_to_*` and
  `dec32_div` of `tests/oracle_saturating.rs` (the exact rational result,
  clamped); grid tests of the same names in `tests/grid_saturating.rs`.
- `checked_ln`, `checked_log2`, `checked_log10`: harnesses `log_kernel_total`,
  `log_short_kernel_total`, `log_round_total`, `log_exact_points`,
  `log_of_non_positive_is_none`; unit tests `log_known_values` and those of
  `src/log.rs`; oracle tests `log_*` (`log_short_kernel_boundaries` for the
  short kernel); grid test `grid_log`; exhaustive test `log_small_arguments`.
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
  `atan2_known_values` and those of `src/atan.rs`; oracle tests `atan_*`; grid
  test `grid_atan`; exhaustive test `atan2_small_arguments`.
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
