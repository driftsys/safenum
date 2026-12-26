# SafeNum

**Exact fixed-point arithmetic for safety-critical systems.**

SafeNum is the numeric companion of
[SafeIO](https://github.com/driftsys/safeio). It is a small, dependency-free,
`no_std` crate of integer-based arithmetic for quantised values such as vehicle
signals: two kinds of number, explicit conversions, and machine-checked bounds.

- `Dec32<D>`: exact decimal, `value = raw * 10^-D`, stored in an `i32`
  (`D <= 9`).
- `Fx32<F>`: binary fixed point, `value = raw * 2^-F`, stored in an `i32`
  (`F <= 30`).
- `Dec64<D>` (`D <= 18`) and `Fx64<F>` (`F <= 62`): the same on an `i64`, for
  quantities that need more range or more resolution.
- **No implicit change of base.** Decimal and binary values are different types.
  Every crossing is one named function with a documented error bound.
- **Explicit rounding.** Every operation that can round takes a `Rounding` mode:
  `Floor`, `Ceil`, `Trunc`, `NearestTiesAway`, `NearestTiesEven`,
  `NearestTiesUp`.
- **No panic, no float, no `unsafe`, no allocation.** Overflow is `checked_*`
  (`Option`) or `saturating_*`. There are no `+`/`-` operators on purpose.
- **Floats only at the border, and only on request.** The optional `float`
  feature converts a value from and to an `f32` or `f64`, in a rounding mode,
  from the bits of the float: no floating-point operation runs, even then.
- **No dependency, unless asked.** The optional `defmt` feature implements
  `defmt::Format`, for logs on a microcontroller without `core::fmt`: a decimal
  value logs its exact text, a binary value its raw integer with its format. The
  optional `serde` feature implements `Serialize` and `Deserialize`: a decimal
  value as its exact text where a person reads the data and as its raw integer
  elsewhere, a binary value as its raw integer, without allocation.

Convention: the sign bit counts in the integer part, as in the `fixed` crate.
`Fx32<24>` is Q8.24 and `Fx32<16>` is Q16.16. In ARM `Qm.n` notation the sign is
extra, so ARM Q15.16 equals `Fx32<16>`.

## Example

```rust
use safenum::{Dec32, Fx32, Rounding};

// 12.34 as an exact decimal with two digits.
let speed = Dec32::<2>::from_raw(1234);
let limit = Dec32::<2>::from_raw(13000);
assert!(speed < limit);
assert_eq!(speed.round_to_int(Rounding::NearestTiesEven), 12);

// Cross to binary Q8.24 for a computation, then come back. Both steps are
// explicit and bounded.
let x: Fx32<24> = speed.saturating_to_fx(Rounding::NearestTiesEven);
let half = Fx32::<24>::from_raw(1 << 23);
let y = x.saturating_mul(half, Rounding::NearestTiesEven);
let out: Dec32<2> = y.saturating_to_dec(Rounding::NearestTiesEven);
assert_eq!(out.raw(), 617); // 6.17
```

## What each type exposes

| Item                                                       | Operations                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| ---------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `Dec32<D>`                                                 | `from_raw`, `raw`, `checked_from_int`, `saturating_from_int`, `checked_sum`, `saturating_sum` and `checked_dot` over slices (exact total, one rounding), constants `SCALE`, `ZERO`, `ONE`, `MIN`, `MAX`, `Default`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
|                                                            | `checked_`/`saturating_` add and sub, `checked_neg`, `checked_abs`, `saturating_neg`, `saturating_abs`, `signum`, `is_zero`, `is_negative`, `checked_abs_diff`, `saturating_abs_diff`, `midpoint`, ordering                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
|                                                            | `checked_mul_int`, `saturating_mul_int`, `checked_div_int`, `checked_mul`, `saturating_mul`, `checked_mul_to`, `checked_div_to`, `checked_mul_add`, `saturating_mul_add` (`a * b + c`, rounded once), `checked_div` (decimal by decimal, rounded once), `checked_sqrt`, `checked_recip`, `checked_hypot`, `checked_exp`, `checked_exp2`, `checked_exp10`, `saturating_hypot`, `saturating_exp`, `saturating_exp2`, `saturating_exp10`, `checked_ln`, `checked_log2`, `checked_log10`, `checked_powi`, `checked_pow`, `sin`, `cos`, `sin_cos`, `sin_turns`, `cos_turns`, `sin_cos_turns` (angles in turns), `checked_atan2`, `atan`, `checked_atan2_turns`, `atan_turns`, `checked_to_degrees`, `saturating_to_degrees`, `to_radians`, `checked_lerp`, `checked_interp`, `round_to_int`, `checked_rescale`, `saturating_rescale` |
|                                                            | `Display`, `parse` (a `const fn`) and `FromStr`, exact in both directions; `checked_text` (a `const fn`) writes the same text into a byte buffer without `core::fmt`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
|                                                            | `checked_to_fx`, `saturating_to_fx`; `fract`, the exact fractional part; `checked_div_euclid`, `checked_rem_euclid` (exact, remainder never negative)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| `Fx32<F>`                                                  | `from_raw`, `raw`, `checked_from_int`, `saturating_from_int`, `checked_sum`, `saturating_sum` and `checked_dot` over slices (exact total, one rounding), constants `SCALE`, `ZERO`, `ONE`, `MIN`, `MAX`, `Default`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
|                                                            | `checked_`/`saturating_` add and sub, `checked_neg`, `checked_abs`, `saturating_neg`, `saturating_abs`, `signum`, `is_zero`, `is_negative`, `checked_abs_diff`, `saturating_abs_diff`, `midpoint`, ordering                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
|                                                            | `checked_mul_int`, `saturating_mul_int`, `checked_div_int`, `checked_mul`, `saturating_mul`, `checked_mul_add`, `saturating_mul_add` (`a * b + c`, rounded once), `checked_div`, `saturating_div`, `checked_sqrt`, `checked_recip`, `checked_hypot`, `checked_exp`, `checked_exp2`, `checked_exp10`, `saturating_hypot`, `saturating_exp`, `saturating_exp2`, `saturating_exp10`, `checked_ln`, `checked_log2`, `checked_log10`, `checked_powi`, `checked_pow`, `sin`, `cos`, `sin_cos`, `sin_turns`, `cos_turns`, `sin_cos_turns` (angles in turns), `checked_atan2`, `atan`, `checked_atan2_turns`, `atan_turns`, `checked_to_degrees`, `saturating_to_degrees`, `to_radians`, `checked_lerp`, `checked_interp`, `round_to_int`, `checked_rescale`, `saturating_rescale`                                                      |
|                                                            | `checked_mul_to`, `saturating_mul_to`, `checked_div_to`, `saturating_div_to`: two formats in, a third out                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
|                                                            | `fract` (the exact fractional part), `checked_div_euclid`, `checked_rem_euclid` (exact, remainder never negative), `checked_to_dec`, `saturating_to_dec`, `display` (decimal text with a chosen number of digits and mode), `parse` (decimal text of any length, rounded once per mode)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         |
| `PI`, `TAU`, `E`, `LN_2`, `SQRT_2`, `FRAC_PI_2`, ...       | the constants of `std::f64::consts` on the four types, at every scale: the nearest value of the format, computed at compile time                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| `FxDisplay<DIGITS>`                                        | what `Fx32::display` returns (`FxDisplay64<DIGITS>` for `Fx64::display`, up to 18 digits): the value rounded to `DIGITS` decimal digits; implements `Display`, `scaled()` gives the integer, `checked_text` writes the text into a byte buffer                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| `Dec64<D>`, `Fx64<F>`                                      | the same two kinds of number on 64 bits (`D <= 18`, `F <= 62`), rounded once through 128 bits: `from_raw`, `raw`, `checked_from_int`, `saturating_from_int`, `checked_sum`, `saturating_sum`, `checked_dot`, the constants, `checked_`/`saturating_` add and sub, `checked_neg`, `checked_abs`, `saturating_neg`, `saturating_abs`, `signum`, `is_zero`, `is_negative`, `checked_abs_diff`, `saturating_abs_diff`, `midpoint`, `checked_mul`, `saturating_mul`, `checked_mul_add`, `saturating_mul_add`, `checked_div`, `saturating_div`, `checked_mul_int`, `saturating_mul_int`, `checked_div_int`, `round_to_int`, `checked_rescale`, `saturating_rescale`, `checked_mul_to`, `saturating_mul_to`, `checked_div_to`, `saturating_div_to`, `checked_sqrt`, `checked_recip`, `checked_hypot` (correctly rounded)               |
|                                                            | `fract`, `checked_div_euclid`, `checked_rem_euclid`, `checked_to_fx`, `saturating_to_fx`, `checked_to_dec`, `saturating_to_dec`; `Display`, `checked_text`, `parse` and `FromStr` for the decimal, `parse` with a mode for the binary                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
|                                                            | `Dec32::to_dec64`, `Fx32::to_fx64` (exact, infallible), `checked_to_dec32`, `checked_to_fx32`, `saturating_to_dec32`, `saturating_to_fx32`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| `Linear<D>`                                                | a signal coding `value = raw * factor + offset`: `new`, `checked_decode` (exact), `encode` (rounded)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| `SignalDef<D>`, `Signal<T>`                                | a coding with its valid raw range and reserved codes; `decode` gives `Valid(value)`, `NotAvailable`, `Error` or `OutOfRange`, `checked_encode` never produces a reserved code; `Display` writes the value or the word of the state                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| `LowPass<F>`                                               | first-order low-pass filter with an exact state: stays between its inputs, reaches a constant input, within two steps of the unrounded filter                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| `MovingAverage<F, N>`                                      | the mean of the last `N` samples, from an exact sum, rounded when read                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          |
| `Integrator<F>`                                            | the sum of the samples times a fixed step, rounded when read, held between two limits without wind-up                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| `Linear64<D>`, `SignalDef64<D>`                            | the same coding on `Dec64<D>`, for a signal that leaves 32 bits; `checked_encode` is `None` if the raw integer leaves `i64`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| `LowPass64<F>`, `MovingAverage64<F, N>`, `Integrator64<F>` | the same three filters on `Fx64<F>`, with an exact 128-bit state                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| `Rounding`                                                 | `Floor`, `Ceil`, `Trunc`, `NearestTiesAway`, `NearestTiesEven`, `NearestTiesUp`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| `div_round`                                                | `i64` division rounded per mode, for every sign combination                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| `ParseDecError`                                            | why a `parse` rejected a text: `Invalid`, `TooManyDigits`, `OutOfRange`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         |

Naming rule: a `checked_` operation returns `None` when the result does not fit
(or the divisor is zero); a `saturating_` operation clamps to the range of the
result (a clamped quotient is `None` on a zero divisor, and only then). Nothing
wraps and nothing panics.

An out-of-range `D` or `F` is a build error (reported by `cargo build` and
`cargo test`, not by `cargo check` alone). Every operation of the 32-bit types
is on integers of at most 64 bits; where a function needs a wider value it holds
it as two 64-bit halves. The 64-bit types use the native `i128` for their
products, quotients and conversions. Scaling by `2^F` is a shift. Scaling by
`10^D` is a division by a compile-time constant, done by a multiplier prepared
at compile time on every target: two 64-bit multiplications in the 32-bit types,
four in the 64-bit ones. A division by a run-time value divides (`checked_div`,
`checked_div_to`, their `saturating_` forms, `checked_div_int`): on a 32-bit
processor that is its software 64-bit division, as in the decimal
`checked_exp2`, `checked_exp10` and `checked_log2`, which divide the raw
argument by the scale once, the arctangent (four divisions for the ratio of its
arguments) and `checked_pow` (two in its reduction). The quotients of the 64-bit
types divide 128 bits by a run-time value with a reciprocal computed by
multiplications, on every target. [What an operation costs](docs/guide/cost.md)
gives the instructions each operation executes on a 32-bit target, as built
(checked on `thumbv7em-none-eabi`, version 0.2.0).

## Verification

The crate builds and passes its tests with Rust 1.88 and later (`just msrv`, run
in CI), and builds for two bare-metal targets without a floating-point unit,
`thumbv7em-none-eabi` and `armv7r-none-eabi` (`just no-std`).

| Level      | Where                 | Covers                                                                                                                                                                                                       |
| ---------- | --------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| Unit       | `src/*.rs`            | values worked out by hand, every tie and sign, every edge of the `i32` and `i64` ranges                                                                                                                      |
| Oracle     | `tests/oracle_*.rs`   | proptest against an exact `i128` definition of every rounding mode                                                                                                                                           |
| Grid       | `tests/grid_*.rs`     | a second `i128` reference over every `D`, every `F` and the extreme parameter combinations, with error bounds, saturation and monotonicity asserted per sample; the round-trip theorem on every `D`/`F` pair |
| Exhaustive | `tests/exhaustive.rs` | full enumeration on small ranges; the `Dec32<2>` to `Fx32<24>` round trip for every value and mode pair; every short text through the parser                                                                 |
| Proof      | `proofs/mod.rs`       | Kani, for the working pair `Dec32<2>` and `Fx32<24>`: no panic, saturation, monotonicity, error bounds, round trip                                                                                           |
| Mutation   | `just mutants`        | every non-equivalent mutant of `src/` is caught by the tests                                                                                                                                                 |
| Link       | `just no-panic`       | a program that calls every public operation links for a bare-metal target only if the compiled code holds no path to a panic                                                                                 |

## Documentation

The [book](docs/README.md) states the mathematics: what a format is, the six
rounding modes and their properties, the rounded division behind every
operation, the error bound of each conversion, the round-trip theorem, and how
errors add up through a computation. Its [reference part](docs/reference/) gives
the contract of each operation and names the tests and Kani harnesses behind it.
Build it with `just book`; every example in it is run by `cargo test`.

The [`examples/`](examples/) directory holds four complete programs, each with
its formats and its error bound stated: decode and filter a signal
(`signal_filter`), a ratio with an error budget (`ratio_budget`), a format
chosen for a lossless round trip (`round_trip`), and text in and out
(`log_text`). Run one with `cargo run --example signal_filter`.

[When to choose SafeNum](docs/guide/comparison.md) compares the crate, property
by property, with floats, `fixed`, `cordic` and `rust_decimal`, and says when
another choice is better.

For an AI coding agent, [`skills/safenum/`](skills/safenum/SKILL.md) is a skill
that states the method as a procedure: choosing the formats, counting the
roundings, choosing each rounding mode, handling overflow, and weighing
precision against cost. Its examples are compiled and run by `cargo test`.

[What a version promises](docs/guide/stability.md) says which changes are
breaking for this crate, values and domains included, and what a 1.0 requires.

```bash
just build   # the full local gate
```

```bash
just kani    # the proof harnesses (needs cargo-kani)
```

```bash
just mutants # mutation testing (needs cargo-mutants)
```

## Scope

This release holds `Dec32`, `Fx32`, the conversions between them, their
mathematical functions, the 64-bit types `Dec64` and `Fx64`, `div_round`, the
rounding modes, the linear coding of signals and three filters. Units and the
extraction of a raw field from a frame are not implemented.

## License

Licensed under the [MIT license](LICENSE).

---

Part of the [DriftSys](https://github.com/driftsys) ecosystem.
