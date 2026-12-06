# Numbers as scaled integers

## Formats

A **format** is a positive rational number \\( s \\), its _step_. A value of the
format is an integer multiple of the step:

\\[ v = r \cdot s, \qquad r \in \mathbb{Z}, \quad -2^{31} \le r \le 2^{31} - 1.
\\]

The integer \\( r \\) is the _raw_ value. It is the only thing stored, in an
`i32`. The step is not stored: it is part of the type.

| Type       | Step \\( s \\)  | Parameter              | Meaning of the parameter       |
| ---------- | --------------- | ---------------------- | ------------------------------ |
| `Dec32<D>` | \\( 10^{-D} \\) | \\( 0 \le D \le 9 \\)  | digits after the decimal point |
| `Fx32<F>`  | \\( 2^{-F} \\)  | \\( 0 \le F \le 30 \\) | bits after the binary point    |

```rust
use safenum::{Dec32, Fx32};

let speed = Dec32::<2>::from_raw(1234); // 1234 * 10^-2 = 12.34
let half = Fx32::<24>::from_raw(1 << 23); // 2^23 * 2^-24 = 0.5
assert_eq!(speed.raw(), 1234);
assert_eq!(half.raw(), 8_388_608);
```

The set of values of a format is a finite, evenly spaced grid. It runs from \\(
-2^{31} s \\) to \\( (2^{31} - 1) s \\): one more step on the negative side, as
for any two's-complement integer.

| Format     | Smallest value | Largest value       | Step               |
| ---------- | -------------- | ------------------- | ------------------ |
| `Dec32<0>` | -2 147 483 648 | 2 147 483 647       | 1                  |
| `Dec32<2>` | -21 474 836.48 | 21 474 836.47       | 0.01               |
| `Dec32<9>` | -2.147 483 648 | 2.147 483 647       | 0.000 000 001      |
| `Fx32<0>`  | -2 147 483 648 | 2 147 483 647       | 1                  |
| `Fx32<16>` | -32 768        | 32 767.999 98...    | 0.000 015 258...   |
| `Fx32<24>` | -128           | 127.999 999 94...   | 0.000 000 059 6... |
| `Fx32<30>` | -2             | 1.999 999 999 06... | 0.000 000 000 93.. |

In general `Dec32<D>` reaches about \\( 2.147 \cdot 10^{9-D} \\) and `Fx32<F>`
reaches \\( 2^{31-F} \\). Every digit or bit given to the fraction is taken from
the range.

## What is exact

Three facts follow from the definition alone. They are the reason the library
can promise exact results for a whole family of operations.

**Same format: sums, differences and comparisons are exact.** For two values \\(
a s \\) and \\( b s \\) of one format,

\\[ a s \pm b s = (a \pm b) s, \qquad a s \lt b s \iff a \lt b. \\]

The operation on values is the same operation on the raw integers. The only
thing that can go wrong is that \\( a \pm b \\) leaves the `i32` range, and that
is reported (`checked_add`) or clamped (`saturating_add`), never hidden.

**Integer multiples are exact.** \\( k \cdot (a s) = (k a) s \\) for any integer
\\( k \\): `checked_mul_int`.

**A finer format of the same base contains the coarser one.** If \\( D \le D'
\\) then \\( a \cdot 10^{-D} = (a \cdot 10^{D'-D}) \cdot 10^{-D'} \\), and
likewise for powers of two. Going to more digits or more bits never rounds
(`checked_rescale`); going to fewer does.

## Why two types

Binary and decimal grids do not coincide.

**Every binary value is a decimal value.** Since \\( 2^{-F} = 5^F \cdot 10^{-F}
\\),

\\[ r \cdot 2^{-F} = (r \cdot 5^F) \cdot 10^{-F}. \\]

A binary fraction with \\( F \\) bits is a decimal fraction with \\( F \\)
digits. For instance \\( 2^{-3} = 0.125 \\).

**Almost no decimal value is a binary value.** Suppose \\( 10^{-D} = m \cdot
2^{-F} \\) for an integer \\( m \\). Then \\( 2^F = m \cdot 10^D = m \cdot 2^D
\cdot 5^D \\), so \\( 5^D \\) divides a power of two. That forces \\( D = 0 \\).
So for every \\( D \ge 1 \\) the step \\( 10^{-D} \\) is not on any binary grid:
0.1 and 0.01 have no exact binary representation, with any number of bits.

More precisely, the decimal value \\( r \cdot 10^{-D} \\) lies on the grid of
`Fx32<F>` exactly when \\( 10^D \\) divides \\( r \cdot 2^F \\). For \\( F \ge D
\\) this is the condition

\\[ 5^D \mid r. \\]

With two digits, the exactly convertible values are the multiples of \\( 25
\cdot 0.01 = 0.25 \\): one decimal value in twenty-five. All the others must be
rounded when they cross to binary.

This is the reason for two types rather than one. A quantity specified in
decimal (a speed in hundredths of km/h, a threshold from a regulation) is held
in `Dec32`, where it is exact and compares exactly. A computation that needs
many multiplications and divisions by arbitrary factors is done in `Fx32`, where
scaling is a shift. The crossing between them is a rounding, so it is a named
function with a mode and a stated bound: see [Conversions](conversions.md).
