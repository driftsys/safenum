# Summary

[Introduction](README.md)

# The mathematics

- [Numbers as scaled integers](math/representation.md)
- [Rounding](math/rounding.md)
- [Rounded division](math/division.md)
- [Decimal arithmetic](math/decimal.md)
- [Binary arithmetic](math/binary.md)
- [Conversions between decimal and binary](math/conversions.md)
- [The round trip](math/round-trip.md)
- [Error propagation](math/errors.md)
- [The 64-bit types](math/wide.md)
- [Signals: factor and offset](math/signals.md)
- [Mathematical functions: the precision contract](math/functions.md)
  - [The square root](math/sqrt.md)
  - [Linear interpolation](math/interpolation.md)
  - [Reciprocal and hypotenuse](math/recip-hypot.md)
  - [Degrees and radians](math/angles.md)
  - [The exponentials](math/exp.md)
  - [The logarithms](math/log.md)
  - [The exponentials on 64 bits](math/wide-exp.md)
  - [The logarithms on 64 bits](math/wide-log.md)
  - [The powers on 64 bits](math/wide-pow.md)
  - [Powers](math/pow.md)
  - [Sine and cosine](math/trig.md)
  - [The arctangent](math/atan.md)
  - [Sine and cosine on 64 bits](math/wide-trig.md)
  - [The arctangent on 64 bits](math/wide-atan.md)
- [Filters: state without drift](math/filters.md)

# Using the library

- [When to choose SafeNum](guide/comparison.md)
- [Choosing a format](guide/choosing.md)
- [What an operation costs](guide/cost.md)
- [Against a reference: accuracy and speed](guide/reference-libraries.md)
- [How the claims are checked](guide/verification.md)
- [Proofs and their limits](guide/proofs.md)
- [What a version promises](guide/stability.md)

# Reference

- [Operation specifications](reference/README.md)
  - [Rounding and div_round](reference/div_round.md)
  - [Dec32](reference/dec.md)
  - [Fx32](reference/fx.md)
  - [Decimal to binary](reference/to_fx.md)
  - [Binary to decimal](reference/to_dec.md)
  - [Dec64 and Fx64](reference/wide.md)
  - [Constants](reference/consts.md)
  - [Signals](reference/signal.md)
  - [Filters](reference/filter.md)
  - [Floating point](reference/float.md)
  - [defmt](reference/defmt.md)
  - [serde](reference/serde.md)
