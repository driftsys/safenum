# Dec\<D\>

`value = raw * 10^-D`, `raw: i32`, `D <= 9` (build error otherwise).
`Dec::<D>::SCALE` is `10^D`, resolved at compile time.

| Operation                          | Result                                           | Fails / saturates when             |
| ---------------------------------- | ------------------------------------------------ | ---------------------------------- |
| `checked_add`, `checked_sub`       | exact sum or difference                          | `None` if it does not fit in `i32` |
| `saturating_add`, `saturating_sub` | exact, clamped to `[MIN, MAX]`                   | clamps                             |
| `checked_neg`, `checked_abs`       | exact                                            | `None` for `Dec::MIN`              |
| `==`, `<`, `cmp`                   | order of the values (same `D` only, by the type) | never                              |
| `round_to_int(mode)`               | `round(raw / 10^D, mode)` as `i32`               | never: the result magnitude is `<= |

Addition, subtraction and comparison are exact: there is no rounding inside a
single scale. There is no multiplication or division on `Dec`; convert to `Fx`.

`round_to_int` is the display rounding. The mode is the caller's regulatory
choice and is never implied.

## Checked by

- Harnesses `dec_add_sub_total`, `dec2_round_to_int_bounded`.
- Tests `dec_add_sub`, `dec_neg_abs_min`, `round_to_int`.
