# Changelog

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
