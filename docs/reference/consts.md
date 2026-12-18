# Constants

The constants of `std::f64::consts` are associated constants of the four types:
`Dec32::<2>::PI`, `Fx64::<40>::LN_2`. Each is the value of the format nearest to
the constant, computed when the program is compiled; there is no rounding mode
to choose, since no constant here lies in the middle of two values.

| Constant                                                        | Value                             |
| --------------------------------------------------------------- | --------------------------------- |
| `PI`, `TAU`                                                     | π, 2π                             |
| `FRAC_PI_2`, `FRAC_PI_3`, `FRAC_PI_4`, `FRAC_PI_6`, `FRAC_PI_8` | π/2, π/3, π/4, π/6, π/8           |
| `FRAC_1_PI`, `FRAC_2_PI`, `FRAC_2_SQRT_PI`                      | 1/π, 2/π, 2/√π                    |
| `E`                                                             | e                                 |
| `LN_2`, `LN_10`                                                 | ln 2, ln 10                       |
| `LOG2_E`, `LOG2_10`, `LOG10_E`, `LOG10_2`                       | log2 e, log2 10, log10 e, log10 2 |
| `SQRT_2`, `FRAC_1_SQRT_2`                                       | √2, 1/√2                          |

```rust
use safenum::{Dec32, Fx32};

assert_eq!(Dec32::<2>::PI, Dec32::from_raw(314));
const HALF_TURN: Fx32<16> = Fx32::<16>::PI; // raw 205887
```

## Semantics

- **Error.** At most half a step of the format: `|raw - c * ONE| <= 1/2`. With
  no fraction (`Dec32<0>`, `Fx64<0>`) the constant is the nearest integer: 3 for
  `PI`, 0 for `FRAC_1_PI`.
- **A format that cannot hold the constant does not compile.** `Fx32<30>` ends
  before 2, so `Fx32::<30>::PI` is refused, as is `Dec32::<9>::PI`. The error
  appears where the constant is used, when code is generated; a format that
  never names the constant is not affected.
- **One source for every scale.** Each constant is stored once, with 127
  significant bits, and a format takes its value from there. The value at one
  scale is therefore the rounding of the constant itself, not of its value at
  another scale: `Dec32::<2>::PI` rescaled to one digit and `Dec32::<1>::PI` are
  both 3.1, but that is a property of π, not a rule.
- **A constant is rounded, and so is what is computed from it.** `PI.sin(mode)`
  is the sine of the rounded π, a small number that is zero only when the format
  is too coarse to show it.

## How a value is taken

The stored integer is `round(c * 2^shift)` with `2^126 <= bits < 2^127`.

- Binary, `F` fraction bits: `bits` shifted right by `shift - F`, rounded on the
  bit below the last one kept.
- Decimal, `D` digits: `bits * 10^D` shifted right by `shift`, rounded the same
  way; the product is taken in two halves so that nothing exceeds 128 bits.

These are two roundings in a row. They give the nearest value unless the
constant lies within `2^-64` of the middle of two values of the format. For the
nineteen constants and every scale (`D <= 18`, `F <= 62`) the closest case is a
thousandth of a step away from a middle (`LOG10_2` with 44 fraction bits), and
the unit test below checks each of the 1558 values.

## Checked by

- Unit tests of `src/consts.rs`:
  `every_constant_is_the_nearest_value_at_every_scale` (each constant, 19
  decimal scales and 63 binary ones, against the constant with 37 decimal
  digits, rounded by a long division that shares nothing with the library's
  shifts), `the_reference_is_the_published_value` (the digits of π, e, √2, ln 2
  and ln 10), `the_constants_agree_with_each_other` (τ and the fractions of π
  share the bits of π), `the_types_take_the_rounded_constant`.
- `tests/constants.rs`: every constant of the four types through the public API,
  against `std::f64::consts`, at six decimal and six binary formats; the widest
  formats by value; use in a `const` item.
- Doctests on `PI` of each type, with the formats that do not compile.
- `checks/consts/gen.py` (`just consts-check`, run in CI): computes each
  constant with 250 digits of working precision, and compares the stored bits
  and the 37-digit reference of the unit tests with what it finds. It also
  replays both roundings on integers at every scale against the correctly
  rounded value. Add a constant there first, then copy its line into
  `src/consts.rs`.

There is no Kani harness: a constant has no input to quantify over, and the unit
test is exhaustive over the scales.
