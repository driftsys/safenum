# Operations: guarantee and cost

The cost is the number of instructions one call executes on
`thumbv7em-none-eabi`, without a floating-point unit: the mean over 64 inputs,
and the most in brackets. The figures are those of
`checks/insn-count/counts.txt`, which CI checks on every change; that file wins
if this table is behind it. They are instruction counts, not times: a division
instruction takes longer than an addition (`docs/guide/cost.md`).

"Exact" means no rounding. "Rounded once" means the true result rounded with the
mode given. "Faithful" means one of the two representable values that enclose
the true result, and the nearer one except within a stated sliver of the
midpoint (`docs/math/functions.md`).

## 32-bit types

| Operation                          | Guarantee                                     | `Fx32`           | `Dec32`          |
| ---------------------------------- | --------------------------------------------- | ---------------- | ---------------- |
| `checked_add`, `checked_sub`       | exact                                         | 3 (9)            | 3 (9)            |
| `checked_mul_int`                  | exact                                         | a few            | a few            |
| `checked_div_int`                  | rounded once                                  | 23 (34)          | 23 (34)          |
| `checked_mul`, `checked_mul_to`    | rounded once                                  | 10 (12)          | 61 (65)          |
| `checked_mul_add`                  | rounded once, on the sum                      | 16 (18)          | 63 (67)          |
| `checked_div`, `checked_div_to`    | rounded once                                  | 116 (240)        | 108 (226)        |
| `checked_rescale`                  | rounded once or exact                         | 9 (12)           | 24 (30)          |
| `round_to_int`                     | rounded once                                  | a few            | 22 (27)          |
| to the other base                  | rounded once                                  | 8 (10)           | 67 (70)          |
| `checked_lerp`                     | rounded once                                  | 19 (22)          | not measured     |
| `checked_recip`                    | rounded once                                  | 99 (120)         | 15 (24)          |
| `checked_sqrt`, `checked_hypot`    | rounded once                                  | 586 (596)        | 586 (595)        |
| `checked_exp`, `checked_exp2`      | faithful                                      | 337 (510)        | 312 (514)        |
| `checked_ln`, `checked_log2`       | faithful                                      | 540 (625)        | 549 (635)        |
| `sin`, `cos`                       | faithful                                      | 610 (784)        | 610 (790)        |
| `sin_cos`                          | faithful, the two values of `sin` and `cos`   | 1085 (1250)      | 1092 (1255)      |
| `sin_turns`, `cos_turns`           | faithful; exact at the quarter turns          | 607 (786)        | 611 (800)        |
| `sin_cos_turns`                    | the two values of `sin_turns` and `cos_turns` | 1077 (1267)      | 1138 (1281)      |
| `checked_powi`                     | exact where small, else faithful              | 637 (2530)       | not measured     |
| `checked_pow`                      | faithful                                      | 1809 (2843)      | 1855 (2890)      |
| `checked_atan2`                    | faithful                                      | 1353 (1819)      | 1369 (1830)      |
| `checked_atan2_turns`              | faithful; exact on the axes and the diagonals | 1378 (2020)      | 1392 (2028)      |
| `checked_to_degrees`, `to_radians` | rounded once                                  | 32 (35), 21 (24) | 32 (35), 21 (24) |

`checked_mul` and `saturating_mul` keep the format of the operands, on the four
types. Name the output with `checked_mul_to` when the formats differ.

## 64-bit types

No mathematical function. `Fx64<32>` and `Dec64<4>` were measured.

| Operation                          | Guarantee             | `Fx64`           | `Dec64`          |
| ---------------------------------- | --------------------- | ---------------- | ---------------- |
| `checked_add`, `checked_sub`       | exact                 | 11 (11)          | 11 (11)          |
| `checked_mul`                      | rounded once          | 62 (67)          | 183 (186)        |
| `checked_div`                      | rounded once          | 356 (368)        | 372 (383)        |
| `checked_div_int`                  | rounded once          | not measured     | 130 (309)        |
| `checked_rescale`                  | rounded once or exact | not measured     | 65 (66)          |
| to the other base                  | rounded once          | 33 (38)          | 160 (162)        |
| `checked_to_degrees`, `to_radians` | rounded once          | 76 (79), 56 (56) | 76 (79), 56 (56) |

## Signals and filters

| Operation                           | Guarantee                                                      | Cost     |
| ----------------------------------- | -------------------------------------------------------------- | -------- |
| `Linear::checked_decode`            | exact                                                          | 5 (9)    |
| `Linear::encode`                    | rounded once                                                   | 67 (104) |
| `LowPass::update`                   | within one step (`2^-F`) of the unrounded filter, nearest mode | 12 (14)  |
| `MovingAverage::update` and `value` | exact sum, rounded once when read                              | 30 (36)  |
| `Integrator::saturating_update`     | exact sum, clamped                                             | 9 (11)   |

## Bounds to quote

| Statement                                                                        | Source                     |
| -------------------------------------------------------------------------------- | -------------------------- |
| A rounding adds at most half a step (nearest) or less than a step (directed)     | `docs/math/errors.md`      |
| Decimal to binary and back is the identity when `2^F > 10^D` (nearest)           | `docs/math/round-trip.md`  |
| The same with a directed mode needs `2^F >= 2 * 10^D`                            | `docs/math/round-trip.md`  |
| A faithful function is within `(1/2 + η)` step (nearest), `η <= 2^-16`           | `docs/math/functions.md`   |
| A directed mode is never on the wrong side, for every function                   | `docs/math/functions.md`   |
| A low-pass output stays between the smallest and largest value received          | `docs/reference/filter.md` |
| A decimal output is within `10^-D / 2 + E` of the truth, `E` the error before it | `docs/math/errors.md`      |
