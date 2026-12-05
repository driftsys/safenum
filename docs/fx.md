# Fx32\<F\>

`value = raw * 2^-F`, `raw: i32`, `F <= 30`. A larger `F` is a build error as
soon as a value is constructed. The sign bit counts in the integer part:
`Fx32<24>` is Q8.24. `Fx32::<F>::SCALE` is `2^F`. `Debug` prints the raw
integer. There is no `Display`: a binary fraction is shown by converting to
`Dec32` with an explicit rounding mode.

| Operation                             | Result                                      | Fails / saturates when                              |
| ------------------------------------- | ------------------------------------------- | --------------------------------------------------- |
| `from_raw`, `raw`                     | the raw integer, unchanged                  | never                                               |
| `checked_from_int(int)`               | the value equal to `int`                    | `None` if `int * 2^F` does not fit in `i32`         |
| `checked_add`, `checked_sub`          | exact sum or difference                     | `None` if it does not fit in `i32`                  |
| `saturating_add`, `saturating_sub`    | exact, clamped to `[MIN, MAX]`              | clamps                                              |
| `checked_neg`, `checked_abs`          | exact                                       | `None` for `Fx32::MIN`                              |
| `==`, `<`, `cmp`                      | order of the values (same `F` only)         | never                                               |
| `saturating_mul(rhs, mode)`           | `sat(round(a * b / 2^F, mode))`             | clamps to `MIN` or `MAX` by the sign of the product |
| `checked_mul(rhs, mode)`              | `round(a * b / 2^F, mode)`                  | `None` if the rounded product does not fit          |
| `saturating_mul_to::<G, OUT>(rhs, m)` | product of `Fx32<F>` and `Fx32<G>` in `OUT` | clamps to the range of `Fx32<OUT>`                  |
| `checked_div(rhs, mode)`              | `round(a * 2^F / b, mode)`                  | `None` if `b == 0` or the quotient does not fit     |
| `round_to_int(mode)`                  | `round(raw / 2^F, mode)` as `i32`           | never                                               |
| `checked_rescale::<F2>(mode)`         | same value with `F2` fractional bits        | `None` if the result does not fit                   |

- **Error** of `saturating_mul`, `checked_mul` and `checked_div` when not
  saturated or `None`: `Floor` and `Trunc` less than `2^-F`; nearest modes at
  most `2^-(F+1)`.
- **`saturating_mul_to`** computes `sat(round(a * b * 2^(OUT - F - G), mode))`.
  When `OUT >= F + G` the product is exact and `mode` is unused. The result
  format is given by the binding (`let c: Fx32<24> = a.saturating_mul_to(b, m)`)
  or explicitly.
- **`checked_rescale`** to more bits multiplies by `2^(F2 - F)`, exactly, and
  ignores `mode`. To fewer bits it computes `round(raw / 2^(F - F2), mode)`,
  which always fits.
- **Intermediates**: the product `|a * b| <= 2^62` and the shifted numerator
  `|a << F| <= 2^61` are held in `i64`. No 128-bit arithmetic.
- **Cost**: every division by `2^k` is a shift and a mask (`shr_round`); only
  `checked_div` performs a 64-bit division.
- **Constants**: `ZERO`, `ONE` (`2^F` fits in `i32` for every allowed `F`),
  `MIN`, `MAX`.

## Checked by

- Harnesses `fx_add_sub_total`, `fx24_mul_total` (result between the floor of
  the exact product and the next value, clamped), `fx24_checked_mul_consistent`,
  `fx24_div_total`, `fx24_from_int_exact`, `fx24_round_to_int_bound`,
  `fx_rescale_16_24`, `fx_mul_to_16_24_16_total`, `fx_mul_to_0_0_24_exact`.
- Limit: for `checked_div`, Kani proves the absence of panic and the zero
  divisor case only (`fx24_div_total`). Its rounding and its range check are
  established by the unit, oracle, grid and exhaustive tests.
- Unit tests in `src/fx.rs` (known values, ties, every edge of the range).
- Oracle tests `mul`, `checked_mul`, `div`, `fx_from_int`, `fx_round_to_int`,
  `fx_add_sub`, `fx_rescale_*`, `mul_to_*`.
- Grid tests `grid_fx_ops` (every `F`), `grid_fx_rescale`, `grid_mul_to`.
- Exhaustive tests `fx4_mul_div_window`, `fx8_rounding_window`.
- `compile_fail` doctests: `Fx32::<31>` cannot be built by `from_raw`,
  `checked_from_int`, `checked_rescale` or `saturating_mul_to`.
