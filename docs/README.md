# Operation specifications

One page per operation: input domain, result, error bound, rounding, and the
tests and Kani harnesses that check it. Harness names refer to
[`proofs/mod.rs`](../proofs/mod.rs); tests to [`tests/`](../tests/).

| Page                      | Operations                                                 |
| ------------------------- | ---------------------------------------------------------- |
| [div_round](div_round.md) | `div_round`, `sat_i32`, `Rounding`                         |
| [to_fx](to_fx.md)         | `Dec<D>::to_fx::<F>`                                       |
| [to_dec](to_dec.md)       | `Fx<F>::to_dec::<D>`                                       |
| [dec](dec.md)             | `Dec<D>` add, sub, neg, abs, compare, `round_to_int`       |
| [fx](fx.md)               | `Fx<F>` add, sub, compare, `saturating_mul`, `checked_div` |

Notation: `round(x, mode)` is the exact rational `x` rounded to an integer by
`mode`; `sat(x)` clamps to `[i32::MIN, i32::MAX]`.
