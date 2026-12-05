# Fx\<F\>

`value = raw * 2^-F`, `raw: i32`, `F <= 30` (build error otherwise). The sign
bit counts in the integer part: `Fx<24>` is Q8.24. `Fx::<F>::ONE_RAW` is `2^F`.

| Operation                          | Result                              | Fails / saturates when                              |
| ---------------------------------- | ----------------------------------- | --------------------------------------------------- |
| `checked_add`, `checked_sub`       | exact sum or difference             | `None` if it does not fit in `i32`                  |
| `saturating_add`, `saturating_sub` | exact, clamped to `[MIN, MAX]`      | clamps                                              |
| `==`, `<`, `cmp`                   | order of the values (same `F` only) | never                                               |
| `saturating_mul(rhs, mode)`        | `sat(round(a * b / 2^F, mode))`     | clamps to `MIN` or `MAX` by the sign of the product |
| `checked_div(rhs, mode)`           | `round(a * 2^F / b, mode)`          | `None` if `b == 0` or the quotient does not fit     |

- **Error** of `saturating_mul` and `checked_div` when not saturated or `None`:
  `Floor` and `Trunc` less than `2^-F`; nearest modes at most `2^-(F+1)`.
- **Intermediates**: the product `|a * b| <= 2^62` and the shifted numerator
  `|a << F| <= 2^61` are held in `i64`.

## Checked by

- Harnesses `fx24_mul_total`, `fx24_div_total`.
- Tests `mul`, `div` (five `F` values, against the `i128` oracle), `fx_add_sub`.
