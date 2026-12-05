# SafeNum

**Exact fixed-point arithmetic for safety-critical systems.**

SafeNum is the numeric companion of
[SafeIO](https://github.com/driftsys/safeio). It is a small, dependency-free,
`no_std` crate of integer-based arithmetic for quantised values such as vehicle
signals: two types, explicit conversions, and machine-checked bounds.

- `Dec<D>`: exact decimal, `value = raw * 10^-D`, stored in an `i32` (`D <= 9`).
- `Fx<F>`: binary fixed point, `value = raw * 2^-F`, stored in an `i32`
  (`F <= 30`).
- **No implicit change of base.** Decimal and binary values are different types.
  Every crossing is one named function with a documented error bound.
- **Explicit rounding.** Every operation that can round takes a `Rounding` mode:
  `Floor`, `Trunc`, `NearestTiesAway`, `NearestTiesEven`.
- **No panic, no float, no `unsafe`, no allocation.** Overflow is `checked_*`
  (`Option`) or `saturating_*`. There are no `+`/`-` operators on purpose.

Convention: the sign bit counts in the integer part, as in the `fixed` crate.
`Fx<24>` is Q8.24 and `Fx<16>` is Q16.16. In ARM `Qm.n` notation the sign is
extra, so ARM Q15.16 equals `Fx<16>`.

## Example

```rust
use safenum::{Dec, Fx, Rounding};

// 12.34 as an exact decimal with two digits.
let speed = Dec::<2>::from_raw(1234);
let limit = Dec::<2>::from_raw(13000);
assert!(speed < limit);
assert_eq!(speed.round_to_int(Rounding::NearestTiesEven), 12);

// Cross to binary Q8.24 for a computation, then come back. Both steps are
// explicit and bounded.
let x: Fx<24> = speed.to_fx(Rounding::NearestTiesEven);
let half = Fx::<24>::from_raw(1 << 23);
let y = x.saturating_mul(half, Rounding::NearestTiesEven);
let out: Dec<2> = y.to_dec(Rounding::NearestTiesEven);
assert_eq!(out.raw(), 617); // 6.17
```

## What each type exposes

| Item        | Operations                                                                                            |
| ----------- | ----------------------------------------------------------------------------------------------------- |
| `Dec<D>`    | `checked_`/`saturating_` add and sub, `checked_neg`, `checked_abs`, ordering, `round_to_int`, `to_fx` |
| `Fx<F>`     | `checked_`/`saturating_` add and sub, ordering, `saturating_mul`, `checked_div`, `to_dec`             |
| `div_round` | `i64` division rounded per mode; the one primitive under every rounding operation                     |
| `sat_i32`   | saturate an `i64` into `i32`                                                                          |

`Dec` has no general multiplication: go through `Fx`. An out-of-range `D` or `F`
is a build error.

## Verification

| Level      | Where                 | Covers                                                                        |
| ---------- | --------------------- | ----------------------------------------------------------------------------- |
| Oracle     | `tests/oracle.rs`     | proptest against an exact `i128` specification, every rounding mode           |
| Exhaustive | `tests/exhaustive.rs` | full enumeration on small ranges; `Dec<2>` to `Fx<24>` round trip is identity |
| Proof      | `proofs/mod.rs`       | Kani: no panic, saturation, monotonicity, error bounds, round trip            |

One specification page per operation lives in [`docs/`](docs/), each linked to
its Kani harness.

```bash
just build   # the full local gate
```

```bash
just kani    # the proof harnesses (needs cargo-kani)
```

## Scope

This release is the minimal version: `Dec`, `Fx`, the two conversions,
`div_round` and the rounding modes. Units, a signal-quality enum, factor and
offset decoding, 64-bit storage, and fixed-point versions of costly functions
(sin, cos, atan2, sqrt, exp, log) are not implemented.

## License

Licensed under the [MIT license](LICENSE).

---

Part of the [DriftSys](https://github.com/driftsys) ecosystem.
