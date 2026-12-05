# Operation specifications

One page per operation: input domain, result, error bound, rounding, and the
tests and Kani harnesses that check it. Harness names refer to
[`proofs/mod.rs`](../proofs/mod.rs); tests to [`tests/`](../tests/).

| Page                      | Operations                                                                         |
| ------------------------- | ---------------------------------------------------------------------------------- |
| [div_round](div_round.md) | `div_round`, `sat_i32`, `Rounding`                                                 |
| [to_fx](to_fx.md)         | `Dec32<D>::to_fx::<F>`                                                             |
| [to_dec](to_dec.md)       | `Fx32<F>::to_dec::<D>`                                                             |
| [dec](dec.md)             | `Dec32<D>` arithmetic, compare, `round_to_int`, `checked_rescale`, `Display`       |
| [fx](fx.md)               | `Fx32<F>` arithmetic, compare, multiply, divide, `round_to_int`, `checked_rescale` |

Notation: `round(x, mode)` is the exact rational `x` rounded to an integer by
`mode`; `sat(x)` clamps to `[i32::MIN, i32::MAX]`.
