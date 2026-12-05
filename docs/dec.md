# Dec32\<D\>

`value = raw * 10^-D`, `raw: i32`, `D <= 9`. A larger `D` is a build error as
soon as a value is constructed (`from_raw`, a constant, `default`, or a
conversion); the check runs when code is generated, so `cargo check` alone does
not report it. `Dec32::<D>::SCALE` is `10^D`, resolved at compile time. `Debug`
prints the raw integer (`Dec32(1234)`).

| Operation                          | Result                                           | Fails / saturates when                           |
| ---------------------------------- | ------------------------------------------------ | ------------------------------------------------ |
| `from_raw`, `raw`                  | the raw integer, unchanged                       | never                                            |
| `checked_from_int(int)`            | the decimal equal to `int`                       | `None` if `int * 10^D` does not fit in `i32`     |
| `checked_add`, `checked_sub`       | exact sum or difference                          | `None` if it does not fit in `i32`               |
| `saturating_add`, `saturating_sub` | exact, clamped to `[MIN, MAX]`                   | clamps                                           |
| `checked_neg`, `checked_abs`       | exact                                            | `None` for `Dec32::MIN`                          |
| `==`, `<`, `cmp`                   | order of the values (same `D` only, by the type) | never                                            |
| `checked_mul_int(k)`               | exact product with the integer `k`               | `None` if it does not fit in `i32`               |
| `checked_div_int(k, mode)`         | `round(raw / k, mode)`                           | `None` if `k == 0`, or for `MIN / -1`            |
| `round_to_int(mode)`               | `round(raw / 10^D, mode)` as `i32`               | never: the magnitude cannot exceed that of `raw` |
| `checked_rescale::<D2>(mode)`      | same value with `D2` digits                      | `None` if `D2 > D` and the result does not fit   |
| `Display`                          | sign, integer part, exactly `D` fraction digits  | never                                            |

Addition, subtraction, comparison, `checked_mul_int`, and `checked_rescale` to
more digits are exact: there is no rounding inside them. There is no
multiplication or division between two decimals; convert to `Fx32`.

- **`checked_div_int`** errs by less than one raw step for `Floor` and `Trunc`,
  and by at most half a raw step for the nearest modes.
- **`checked_rescale`** to fewer digits computes
  `round(raw / 10^(D - D2), mode)` and always fits. To more digits it multiplies
  by `10^(D2 - D)` and ignores `mode`.
- **`round_to_int`** is the display rounding. The mode is the caller's
  regulatory choice and is never implied.
- **`Display`** writes exact text such as `-12.34`, `0.05`, or `7` for `D = 0`.
  It ignores the formatter's width, fill and precision.
- **Constants**: `ZERO`, `ONE` (`10^D` fits in `i32` for every allowed `D`),
  `MIN`, `MAX`.

## Checked by

- Harnesses `dec_add_sub_total`, `dec2_round_to_int_bounded`,
  `dec2_from_int_exact`, `dec2_mul_int_exact`, `dec2_div_int_total`,
  `dec_rescale_2_4`.
- Unit tests in `src/dec.rs` (known values, every edge of the `i32` range).
- Oracle tests `dec_add_sub`, `dec_neg_abs_min`, `from_int`, `mul_int`,
  `div_int`, `display`, `round_to_int`, `rescale_*`.
- Grid tests `grid_dec_ops` (every `D`), `grid_dec_rescale` (every pair).
- Exhaustive test `dec2_rounding_window`.
- `compile_fail` doctests: `Dec32::<10>` cannot be built by `from_raw`,
  `checked_from_int` or `checked_rescale`.
