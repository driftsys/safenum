# Changelog

## [0.2.0] (2026-12-07)

### Documentation

- **docs:** add a page on the Kani proofs and their limits ([#42]) ([d50f47a])
- **docs:** state the precision contract for mathematical functions ([#40])
  ([ec2dbfc])

### Features

- **fx:** add the 64-bit types Fx64 and Dec64 ([#57]) ([3c2bd1f])
- **fx:** add filters with an exact state: low-pass, moving average, integrator
  ([#56]) ([2b77714])
- **convert:** add the linear coding of signals and their validity ([#54])
  ([704971d])
- **fx:** print a binary value in decimal with explicit digits and mode ([#53])
  ([859e9e0])
- **convert:** add the arctangent checked_atan2 and atan ([#55]) ([f211418])
- **convert:** add sine and cosine ([#51]) ([71a5a2b])
- **fx:** add the clamped quotient and the quotient of two decimals ([#52])
  ([077e66a])
- **convert:** add the power with a fractional exponent checked_pow ([#50])
  ([0ce241b])
- **convert:** add integer powers checked_powi ([#49]) ([ffa09e7])
- **convert:** add faithful logarithms ln, log2 and log10 ([#48]) ([d6b4320])
- **convert:** add faithful exponentials in base e, 2 and 10 ([#47]) ([04def59])
- **convert:** add a correctly rounded reciprocal and hypotenuse ([#44])
  ([24b144e])
- **convert:** add linear interpolation and table lookup to both types ([#43])
  ([26de2af])
- **convert:** add a correctly rounded square root to both types ([#41])
  ([62fb184])

[0.2.0]: https://github.com/driftsys/safenum/compare/v0.1.0...v0.2.0
[d50f47a]: https://github.com/driftsys/safenum/commit/d50f47a
[#42]: https://github.com/driftsys/safenum/issues/42
[ec2dbfc]: https://github.com/driftsys/safenum/commit/ec2dbfc
[#40]: https://github.com/driftsys/safenum/issues/40
[3c2bd1f]: https://github.com/driftsys/safenum/commit/3c2bd1f
[#57]: https://github.com/driftsys/safenum/issues/57
[2b77714]: https://github.com/driftsys/safenum/commit/2b77714
[#56]: https://github.com/driftsys/safenum/issues/56
[704971d]: https://github.com/driftsys/safenum/commit/704971d
[#54]: https://github.com/driftsys/safenum/issues/54
[859e9e0]: https://github.com/driftsys/safenum/commit/859e9e0
[#53]: https://github.com/driftsys/safenum/issues/53
[f211418]: https://github.com/driftsys/safenum/commit/f211418
[#55]: https://github.com/driftsys/safenum/issues/55
[71a5a2b]: https://github.com/driftsys/safenum/commit/71a5a2b
[#51]: https://github.com/driftsys/safenum/issues/51
[077e66a]: https://github.com/driftsys/safenum/commit/077e66a
[#52]: https://github.com/driftsys/safenum/issues/52
[0ce241b]: https://github.com/driftsys/safenum/commit/0ce241b
[#50]: https://github.com/driftsys/safenum/issues/50
[ffa09e7]: https://github.com/driftsys/safenum/commit/ffa09e7
[#49]: https://github.com/driftsys/safenum/issues/49
[d6b4320]: https://github.com/driftsys/safenum/commit/d6b4320
[#48]: https://github.com/driftsys/safenum/issues/48
[04def59]: https://github.com/driftsys/safenum/commit/04def59
[#47]: https://github.com/driftsys/safenum/issues/47
[24b144e]: https://github.com/driftsys/safenum/commit/24b144e
[#44]: https://github.com/driftsys/safenum/issues/44
[26de2af]: https://github.com/driftsys/safenum/commit/26de2af
[#43]: https://github.com/driftsys/safenum/issues/43
[62fb184]: https://github.com/driftsys/safenum/commit/62fb184
[#41]: https://github.com/driftsys/safenum/issues/41

## 0.1.0 (2026-12-05)

### Documentation

- **docs:** start the book: the mathematics, a guide and the reference ([#38])
  ([2fefd2b])

### Features

- **convert:** settle the public API before the first release ([#37])
  ([08a3df6])
- **convert:** add Dec32, Fx32 and bounded decimal-binary conversions ([#36])
  ([49fb53c])

### BREAKING CHANGES

- to_fx/to_dec are renamed; sat_i32 is no longer public;
Rounding has two new variants; div_round returns Some for negative
divisors at the edges of i64.

[2fefd2b]: https://github.com/driftsys/safenum/commit/2fefd2b
[#38]: https://github.com/driftsys/safenum/issues/38
[08a3df6]: https://github.com/driftsys/safenum/commit/08a3df6
[#37]: https://github.com/driftsys/safenum/issues/37
[49fb53c]: https://github.com/driftsys/safenum/commit/49fb53c
[#36]: https://github.com/driftsys/safenum/issues/36
