# Operation specifications

One page per group of operations: input domain, result, error bound, rounding,
and the tests and Kani harnesses that check it. Harness names refer to
[`proofs/mod.rs`](https://github.com/driftsys/safenum/blob/main/proofs/mod.rs);
tests to [`tests/`](https://github.com/driftsys/safenum/tree/main/tests). The
mathematics behind each statement is in the first part of this book.

| Page                      | Operations                                                                                                         |
| ------------------------- | ------------------------------------------------------------------------------------------------------------------ |
| [div_round](div_round.md) | `Rounding`, `div_round`, the internal kernels                                                                      |
| [to_fx](to_fx.md)         | `Dec32<D>::checked_to_fx::<F>`, `saturating_to_fx::<F>`                                                            |
| [to_dec](to_dec.md)       | `Fx32<F>::checked_to_dec::<D>`, `saturating_to_dec::<D>`                                                           |
| [dec](dec.md)             | `Dec32<D>` arithmetic, compare, decimal multiply, `round_to_int`, rescale, display, parsing                        |
| [fx](fx.md)               | `Fx32<F>` arithmetic, compare, multiply, divide, `round_to_int`, rescale, `display`                                |
| [signal](signal.md)       | `Linear<D>` (factor and offset), `Signal<T>`, `SignalDef<D>`, and `Linear64<D>`, `SignalDef64<D>` on 64 bits       |
| [filter](filter.md)       | `LowPass<F>`, `MovingAverage<F, N>`, `Integrator<F>`, and their 64-bit forms                                       |
| [wide](wide.md)           | `Dec64<D>`, `Fx64<F>`: arithmetic, conversions, text, and the passage to and from the 32-bit types                 |
| [consts](consts.md)       | `PI`, `TAU`, `E`, `LN_2`, `SQRT_2` and the other constants of `std::f64::consts`, on the four types at every scale |
| [float](float.md)         | `checked_from_f64`, `checked_from_f32`, `to_f64`, `to_f32` on `Dec32<D>` and `Fx32<F>` (feature `float`)           |
| [defmt](defmt.md)         | `defmt::Format` for the numeric types, `Signal<T>`, `Rounding` and `ParseDecError` (feature `defmt`)               |
| [serde](serde.md)         | `Serialize` and `Deserialize` for `Dec32<D>`, `Dec64<D>`, `Fx32<F>` and `Fx64<F>` (feature `serde`)                |

Notation: `round(x, mode)` is the exact rational `x` rounded to an integer by
`mode`; `sat(x)` clamps to `[i32::MIN, i32::MAX]`; `fit(x)` is `Some(x)` when
`x` is in that range and `None` otherwise. A `saturating_` operation returns
`sat(...)`, a `checked_` operation returns `fit(...)`.

Evidence comes in five layers. Each page names the specific items.

- **Unit tests** in `src/*.rs`: values worked out by hand, every tie and sign,
  one column per rounding mode.
- **`tests/oracle_*.rs`**: proptest against an exact `i128` definition of each
  rounding mode, on a few parameter combinations.
- **`tests/grid_*.rs`**: a second, independent `i128` reference over every `D`,
  every `F` and the extreme combinations of the two- and three-parameter
  operations, with error bounds, saturation direction and monotonicity asserted
  on every sample.
- **`tests/exhaustive.rs`**: full enumeration on small ranges.
- **`proofs/mod.rs`**: Kani harnesses, mostly for the working pair `Dec32<2>`
  and `Fx32<24>`. Kani proves each property for every input of the domain its
  harness states (all `i32` or `i64` values unless the harness says 8-bit,
  16-bit or short texts); other instantiations rely on the tests.

An out-of-range `D` or `F` is rejected when code is generated: `cargo build` and
`cargo test` report it, `cargo check` alone does not.
