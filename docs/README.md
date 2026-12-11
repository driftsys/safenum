# SafeNum

**Exact fixed-point arithmetic for safety-critical systems.**

SafeNum is a small Rust library for quantities that are known to a fixed
resolution: a speed in hundredths of km/h, a level in tenths of a percent, a
gain in Q2.30. It stores them as integers, computes on them with integer
arithmetic only, and makes every loss of precision an explicit, bounded, named
step.

This book states what the library computes, as mathematics, and proves the
properties it promises. The reference pages then give the exact contract of each
operation and the tests and proofs that check it.

## Why not floating point

- **Decimal values are not representable.** 0.1 and 0.01 have no finite binary
  expansion. A threshold of 130.00 km/h compared with a floating-point speed is
  a comparison between two approximations.
- **Rounding is implicit.** Every floating-point operation rounds, in a mode set
  elsewhere, with an error that depends on the magnitude of the operands.
  Nothing in the code shows where precision was lost or how much.
- **Evidence is hard to produce.** The set of values is irregular, which makes
  exhaustive testing and model checking impractical, and results can depend on
  the compiler and the target.
- **Small targets have no FPU.**

A scaled integer has none of these problems: its values are evenly spaced, its
exact operations are exact, and each of its rounding steps can be stated as a
one-line formula with a one-line bound.

## The design in five rules

1. **Two kinds of number, two bases.** `Dec32<D>` is \\( r \cdot 10^{-D} \\) and
   `Fx32<F>` is \\( r \cdot 2^{-F} \\), with \\( r \\) an `i32`; `Dec64<D>` and
   `Fx64<F>` are the same with an `i64`. The scale is part of the type; values
   of different formats cannot be mixed by accident.
2. **No implicit change of base.** Crossing between decimal and binary is a
   function call with a rounding mode and a documented error bound.
3. **Every rounding is chosen by the caller.** Any operation that can round
   takes a `Rounding` mode. There is no default.
4. **Overflow is never silent.** An operation is `checked_` (returns `None`) or
   `saturating_` (clamps). There are no arithmetic operators, so no call site
   can overflow without saying how it handles it.
5. **Nothing else.** No floating-point operation, no `unsafe`, no allocation, no
   panic, no dependency, `no_std`. The optional `float` feature
   [converts from and to the bits of a float](reference/float.md), on integers.
   The optional `defmt` feature adds [`defmt::Format`](reference/defmt.md), and
   defmt with it. The optional `serde` feature adds
   [`Serialize` and `Deserialize`](reference/serde.md), and serde with them.
   Every operation of the 32-bit types is on integers of at most 64 bits; the
   64-bit types use 128-bit integers inside.

## A first example

```rust
use safenum::{Dec32, Fx32, Rounding};

// 12.34 as an exact decimal with two digits.
let speed = Dec32::<2>::from_raw(1234);
let limit: Dec32<2> = "130".parse().unwrap();
assert!(speed < limit);

// Cross to binary Q8.24 for a computation, then come back.
let x: Fx32<24> = speed.saturating_to_fx(Rounding::NearestTiesEven);
let half = Fx32::<24>::from_raw(1 << 23);
let y = x.saturating_mul(half, Rounding::NearestTiesEven);
let out: Dec32<2> = y.saturating_to_dec(Rounding::NearestTiesEven);
assert_eq!(out.to_string(), "6.17");
```

## How to read this book

**The mathematics** builds up from the definition of a format to the properties
of a whole computation. Each chapter states its results as numbered properties
with proofs, and can be read without the code.

**Using the library** turns those results into a method for choosing formats and
modes, and explains how the claims are verified.

**Reference** has one page per group of operations: domain, result, error bound,
failure cases, and the names of the tests and proofs behind them.

## Notation

| Symbol                                             | Meaning                                                               |
| -------------------------------------------------- | --------------------------------------------------------------------- |
| \\( r \\), \\( a \\), \\( b \\)                    | raw integers, as stored                                               |
| \\( D \\), \\( F \\)                               | digits after the decimal point; bits after the binary point           |
| \\( \lfloor x \rfloor \\), \\( \lceil x \rceil \\) | largest integer not above, smallest integer not below \\( x \\)       |
| \\( \rho(x) \\)                                    | the exact number \\( x \\) rounded to an integer by the mode in force |
| \\( \operatorname{fit}(x) \\)                      | `Some(x)` if \\( -2^{31} \le x \le 2^{31} - 1 \\), else `None`        |
| \\( \operatorname{sat}(x) \\)                      | \\( x \\) clamped to that range                                       |
| \\( m \mid n \\)                                   | \\( m \\) divides \\( n \\)                                           |
