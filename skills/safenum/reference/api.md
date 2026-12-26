# The interface at a glance

Signatures an agent otherwise has to guess. `docs/reference/` has the contract
of each; this page only lists them. `m` is a `Rounding`.

## Every numeric type

`Dec32<D>`, `Fx32<F>`, `Dec64<D>`, `Fx64<F>` are `Copy` and implement `Eq`,
`Ord` and `Hash`: `==`, `<` and `max` are exact and need no method. They have no
arithmetic operator.

| Item                                                                                            | Notes                                                                                                                          |
| ----------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------ |
| `ZERO`, `ONE`, `MIN`, `MAX`                                                                     | constants                                                                                                                      |
| `PI`, `TAU`, `E`, `LN_2`, `LN_10`, `SQRT_2`, `FRAC_PI_2`, ... (the names of `std::f64::consts`) | the nearest value of the format, a compile-time constant; a format too narrow for it does not compile                          |
| `from_raw(i32) -> Self`, `raw() -> i32`                                                         | the scaled integer; `i64` for the 64-bit types                                                                                 |
| `checked_from_int(i32) -> Option<Self>`, `saturating_from_int(i32) -> Self`                     | the value equal to an integer                                                                                                  |
| `T::checked_sum(&xs)`, `T::saturating_sum(&xs)`, `T::checked_dot(&xs, &ys, m)`                  | exact sum; dot product rounded once on the total, whatever the length; `None` if the lengths differ or the result does not fit |
| `checked_add`, `checked_sub`, `checked_neg`, `checked_abs`                                      | `Option<Self>`, exact                                                                                                          |
| `saturating_neg()`, `saturating_abs()`                                                          | `Self`, exact, `MAX` for `MIN`                                                                                                 |
| `signum() -> i32` (`i64` on the 64-bit types), `is_zero()`, `is_negative()`                     | exact; the sign is an integer for `checked_mul_int`                                                                            |
| `checked_abs_diff(rhs)`, `saturating_abs_diff(rhs)`                                             | the exact distance, `None` or `MAX` when it exceeds `MAX`                                                                      |
| `midpoint(rhs, m) -> Self`                                                                      | the mean, rounded once, never overflows                                                                                        |
| `saturating_add`, `saturating_sub`                                                              | `Self`, clamped                                                                                                                |
| `checked_mul_add(rhs, addend, m)`, `saturating_mul_add(rhs, addend, m)`                         | `self * rhs + addend`, rounded once on the sum; a product out of range alone is fine if the sum fits                           |
| `checked_mul_int(i32)`, `saturating_mul_int(i32)`                                               | `Option<Self>`, exact                                                                                                          |
| `checked_div_int(i32, m)`                                                                       | `Option<Self>`; `None` for a zero divisor                                                                                      |
| `checked_div_euclid(rhs) -> Option<i32>`, `checked_rem_euclid(rhs)`                             | how many whole `rhs`, and the rest in `[0, abs(rhs))`; exact, `None` for a zero divisor                                        |
| `checked_div(rhs, m)`                                                                           | same format in and out                                                                                                         |
| `checked_mul_to::<G, OUT>(rhs, m)`, `checked_div_to::<G, OUT>(rhs, m)`                          | 32-bit types only: operand in format `G`, result in `OUT`, both usually inferred                                               |
| `checked_rescale::<N>(m)`, `saturating_rescale::<N>(m)`                                         | to another scale of the same base                                                                                              |
| `round_to_int(m) -> i32`                                                                        | the nearest integer per `m`                                                                                                    |
| `fract()`                                                                                       | the exact fractional part, of the sign of the value; `round_to_int(Trunc)` is the other part                                   |

A quotient returns `None` for a zero divisor and for a result that does not fit,
without saying which. Compare the divisor with `ZERO` first when the caller must
tell them apart.

## Between the bases

| From    | Method                                        | Result     |
| ------- | --------------------------------------------- | ---------- |
| `Dec32` | `checked_to_fx::<F>(m)`, `saturating_to_fx`   | `Fx32<F>`  |
| `Fx32`  | `checked_to_dec::<D>(m)`, `saturating_to_dec` | `Dec32<D>` |

The 64-bit types have the same pair between `Dec64` and `Fx64`. Between widths,
at the same scale: `to_dec64()` and `to_fx64()` widen exactly;
`checked_to_dec32()` and `checked_to_fx32()` narrow, `None` if the value does
not fit; `saturating_to_dec32()` and `saturating_to_fx32()` clamp.

## Text

- `Dec32` and `Dec64` implement `Display` (every digit of the format) and
  `FromStr`; `Dec32::parse(&str) -> Result<Self, ParseDecError>` is the `const`
  form. Parsing never rounds: more than `D` fractional digits is
  `ParseDecError::TooManyDigits`; the other errors are `Invalid` and
  `OutOfRange`.
- `Fx32` has no `Display`. `display::<DIGITS>(m)` gives a value that has one,
  `DIGITS` from 0 to 9.

## Functions (32-bit types only)

`checked_sqrt(m)`, `checked_recip(m)`, `checked_hypot(rhs, m)`,
`checked_exp(m)`, `checked_exp2(m)`, `checked_exp10(m)`, `checked_ln(m)`,
`checked_log2(m)`, `checked_log10(m)`, `checked_powi(i32, m)`,
`checked_pow(rhs, m)`, `checked_atan2(x, m)`: each `Option<Self>`, `None`
outside the domain or the range. `sin(m)`, `cos(m)`, `atan(m)`: `Self`; they
cannot fail. `sin_cos(m)`: `(Self, Self)`, both from one reduction.
`saturating_hypot(rhs, m)`, `saturating_exp(m)`, `saturating_exp2(m)`,
`saturating_exp10(m)`: `Self`, `MAX` where the checked form returns `None`.
`saturating_recip(m)`, `saturating_div_int(k, m)`, `saturating_div_euclid(rhs)`,
`saturating_ln(m)`, `saturating_log2(m)`, `saturating_log10(m)`,
`saturating_powi(n, m)`, `saturating_pow(rhs, m)`, `saturating_atan2(x, m)`,
`T::saturating_dot(&xs, &ys, m)`: each an `Option`, clamped to `MIN` or `MAX` on
the side of the true result where it does not fit, and `None` only where the
operation has no value at all (a zero divisor, the logarithm of a value that is
not positive, zero to a negative power, the origin, two lengths). Generated code
that needs a value in every cycle picks its own for that `None` and raises a
fault flag. `checked_atan2_turns(x, m)` (`None` at the origin only) and
`atan_turns(m)` give the angle in turns, exact on the axes and the diagonals.
Angles are in radians, except for `sin_turns(m)`, `cos_turns(m)` and
`sin_cos_turns(m)`, which take turns (one is a full turn) and are exact at the
quarter turns, on the four types. Between radians and degrees:
`checked_to_degrees(m)`, `saturating_to_degrees(m)` and `to_radians(m)` convert,
correctly rounded, on the four types. `checked_lerp` and `checked_interp`
interpolate between two values and in a table. `saturating_interp` holds the
table at its first and last value outside it, and is `None` only for an empty or
mismatched table.

## Signals

```text
Linear::<D>::new(factor: Dec32<D>, offset: Dec32<D>) -> Option<Linear<D>>   // None for a zero factor
linear.checked_decode(raw: i64) -> Option<Dec32<D>>                         // exact
linear.encode(value: Dec32<D>, m) -> i64

SignalDef::<D> { coding: Linear<D>, raw_min: i64, raw_max: i64,
                 not_available: Option<i64>, error: Option<i64> }
def.decode(raw: i64) -> Signal<Dec32<D>>
def.checked_encode(value: Dec32<D>, m) -> Option<i64>

enum Signal<T> { Valid(T), NotAvailable, Error, OutOfRange }
signal.valid() -> Option<T>,  signal.is_valid() -> bool
```

## Filters (on `Fx32<F>`)

```text
LowPass::<F>::new(shift: u32, initial: Fx32<F>, m) -> Option<Self>   // None for shift > 30
low_pass.update(x: Fx32<F>) -> Fx32<F>      // the new output
low_pass.value() -> Fx32<F>,  low_pass.reset(value)

MovingAverage::<F, N>::new() -> Self
average.update(x: Fx32<F>),  average.value(m) -> Option<Fx32<F>>   // None while empty

Integrator::<F>::new(dt: Fx32<G>, min: Fx32<F>, max: Fx32<F>) -> Option<Self>
integrator.saturating_update(x: Fx32<F>),  integrator.value(m) -> Fx32<F>,  integrator.is_saturated() -> bool
```

- **No headroom is needed in `F`.** The state of a filter is a 64-bit integer
  held outside the format: the range rule applies to the samples and the outputs
  only, and an output always lies between the smallest and the largest value
  received (`docs/reference/filter.md`).
- **The error of a low-pass output** against the same filter computed without
  rounding is at most one step of `Fx32<F>` (`2^-F`) with a nearest mode, at
  every sample; it does not grow with the number of samples.
- **Starting a low-pass.** There is no "empty" low-pass: `new` takes the
  starting output. When no sample has arrived yet, hold an `Option<LowPass<F>>`
  and create the filter from the first valid sample.
