# The 64-bit types

`Dec32` and `Fx32` trade range against resolution inside 32 bits: with six
decimal digits the largest value is 2 147.483 647. Some quantities need both: a
distance in millimetres over the life of a vehicle, a time in microseconds, an
energy counter, an amount. `Dec64<D>` and `Fx64<F>` are the same two kinds of
number on a 64-bit raw integer:

\\[ \text{Dec64<D>}: v = r \cdot 10^{-D}, \quad 0 \le D \le 18, \qquad
\text{Fx64<F>}: v = r \cdot 2^{-F}, \quad 0 \le F \le 62, \\]

with \\( -2^{63} \le r \le 2^{63} - 1 \\). The limits on \\( D \\) and \\( F \\)
are those for which the value one is representable: \\( 10^{18} \lt 2^{63} \lt
10^{19} \\), and \\( 2^{62} \lt 2^{63} \\).

| Format      | Largest value                 | Step             |
| ----------- | ----------------------------- | ---------------- |
| `Dec64<0>`  | 9 223 372 036 854 775 807     | 1                |
| `Dec64<3>`  | 9 223 372 036 854 775.807     | 0.001            |
| `Dec64<9>`  | 9 223 372 036.854 775 807     | \\( 10^{-9} \\)  |
| `Dec64<18>` | 9.223 372 036 854 775 807     | \\( 10^{-18} \\) |
| `Fx64<32>`  | 2 147 483 647.999 999 999 7.. | \\( 2^{-32} \\)  |
| `Fx64<62>`  | 1.999 999 999 999 999 999 7.. | \\( 2^{-62} \\)  |

The statements of the first chapters on rounding, on the exact operations, on
products, quotients, rescaling, conversions and the decimal text hold with 64 in
place of 32 and 128 in place of 64. This chapter states what changes: the width
of the intermediate values, and the kernel that rounds them. What the 64-bit
types do not have is listed under [Limits](#limits).

```rust
use safenum::{Dec64, Fx64, Rounding};

// An odometer in millimetres: 300 000 km is 3 * 10^11 mm, beyond 32 bits.
let odometer: Dec64<3> = "300000000.000".parse().unwrap(); // metres
let trip: Dec64<3> = "12.345".parse().unwrap();
let total = odometer.checked_add(trip).unwrap();
assert_eq!(total.to_string(), "300000012.345");

// A product needs 128 bits inside and is rounded once.
let rate: Dec64<3> = "0.621".parse().unwrap(); // miles per kilometre, 3 digits
let miles = total.checked_mul(rate, Rounding::NearestTiesEven).unwrap();
assert_eq!(miles.to_string(), "186300007.666");

// To binary and back.
let x: Fx64<32> = trip.checked_to_fx(Rounding::NearestTiesEven).unwrap();
let back: Dec64<3> = x.checked_to_dec(Rounding::NearestTiesEven).unwrap();
assert_eq!(back, trip);
```

## The 128-bit kernel

A product of two raw values has a magnitude of at most \\( 2^{126} \\), and a
raw value scaled for a quotient or a conversion at most \\( 2^{125} \\). These
integers are held in the native `i128`. They are rounded by one function, in two
forms:

- \\( \rho(n / d) \\) for \\( d \gt 0 \\): the floor quotient \\( q \\) and the
  remainder \\( 0 \le t \lt d \\) come from one Euclidean division;
- \\( \rho(n / 2^k) \\) for \\( k \le 126 \\) (the types use \\( k \le 62 \\)):
  \\( q \\) is an arithmetic shift and \\( t \\) the bits shifted out.

Both then apply the same rule to \\( (q, t, d) \\) and the sign of \\( n \\).

**W1 (the kernel is the definition).** The result is \\( q \\) when \\( t = 0
\\). Otherwise it is \\( q \\) or \\( q + 1 \\): `Floor` takes \\( q \\), `Ceil`
\\( q + 1 \\), `Trunc` takes \\( q + 1 \\) exactly when \\( n \lt 0 \\); a
nearest mode takes \\( q + 1 \\) when \\( t \gt d - t \\), \\( q \\) when \\( t
\lt d - t \\), and on a tie (\\( t = d - t \\)) `NearestTiesUp` takes \\( q + 1
\\), `NearestTiesAway` takes \\( q + 1 \\) exactly when \\( n \gt 0 \\), and
`NearestTiesEven` the even one of the two. This is the rounding of
[the second chapter](rounding.md), and nothing overflows.

_Proof._ \\( n / d = q + t / d \\) with \\( 0 \le t / d \lt 1 \\), so \\( q \\)
is the floor and \\( q + 1 \\) the ceiling when \\( t \ne 0 \\). Truncation is
the floor of a positive number and the ceiling of a negative one. The fraction
is above, below or equal to one half as \\( t \\) compares to \\( d - t \\), a
comparison of two numbers below \\( d \\): doubling \\( t \\) could overflow,
this cannot. On a tie the candidate away from zero is the ceiling of a positive
number and the floor of a negative one. Finally \\( \lvert q + 1 \rvert \le
\lvert n \rvert \\) whenever \\( t \ne 0 \\), so the result fits. ∎

## Arithmetic

Sums, differences, negation, absolute value, comparison, and products and
quotients by an integer are exact operations on the raw `i64`, with the same
`checked_` and `saturating_` forms as the 32-bit types.

**W2 (product and quotient, rounded once).** With \\( S = 2^F \\) or \\( 10^D
\\), the scale of the format:

\\[ a \times b \mapsto \rho\left(\frac{r_a r_b}{S}\right), \qquad a / b \mapsto
\rho\left(\frac{r_a S}{r_b}\right). \\]

The numerators are exact: \\( \lvert r_a r_b \rvert \le 2^{126} \\) and \\(
\lvert r_a S \rvert \le 2^{63} \cdot 2^{62} = 2^{125} \\). The result is the
exact product or quotient rounded once: within one step in a directed mode, half
a step in a nearest mode. It is then checked against the `i64` range (`None`
beyond, or the end of the range for `saturating_mul` and `saturating_div`). A
quotient by zero is `None`; a negative divisor is handled by negating both
terms, which gives the same rational over a positive integer.

**W3 (conversions).** Between `Dec64<D>` and `Fx64<F>`:

\\[ \text{to binary: } \rho\left(\frac{r \cdot 2^F}{10^D}\right), \qquad
\text{to decimal: } \rho\left(\frac{r \cdot 10^D}{2^F}\right), \\]

with numerators of at most \\( 2^{125} \\) and \\( 2^{63} \cdot 10^{18} \lt
2^{123} \\). The statements of [the chapter on conversions](conversions.md)
hold: one rounding, an error below one step of the destination (half a step for
a nearest mode), monotonicity, and exactness of the conversion to decimal when
\\( D \ge F \\). Their proofs use the width of the integers only to show that
the numerator is exact, which is the case here.

**W4 (round trip).** [The round-trip theorem](round-trip.md) holds unchanged: a
`Dec64<D>` converted to `Fx64<F>` and back with a nearest mode is unchanged if
\\( 10^D \lt 2^F \\) for a nearest way there, or \\( 2 \cdot 10^D \le 2^F \\)
for a directed one, provided the binary value is in range. Its proof does not
mention the width. With 62 bits the condition can be met up to \\( D = 18 \\)
(\\( 2 \cdot 10^{18} \lt 2^{62} \\)), where the binary range is then from \\( -2
\\) to just below \\( 2 \\). The mirror statement, from binary to decimal and
back, holds in the same way under the conditions of that chapter.

## Between 32 and 64 bits

`to_dec64` and `to_fx64` widen a 32-bit value to the 64-bit type with the same
\\( D \\) or \\( F \\): the raw integer is the same, nothing is rounded and
nothing can fail. `checked_to_dec32` and `checked_to_fx32` go back when the raw
integer fits 32 bits, and return `None` otherwise; they exist only for a format
the 32-bit type has (\\( D \le 9 \\), \\( F \le 30 \\)), and are a build error
for another. Changing the number of digits or bits is `checked_rescale`, a
separate and explicit step, so that a rounding is never hidden in a change of
width.

## Interpolation

`checked_lerp` and `checked_interp` are those of the 32-bit types
([Linear interpolation](interpolation.md)): the exact interpolated value,
rounded once.

**W10 (interpolation, rounded once).** Let \\( y_0 \\) and \\( y_1 \\) be two
raw integers of 64 bits and \\( 0 \le n \le d \\) with \\( 0 \lt d \lt 2^{64}
\\). The functions return

\\[ \rho\left( y_0 + \frac{(y_1 - y_0) n}{d} \right), \\]

which lies between \\( y_0 \\) and \\( y_1 \\) and so always fits.

_Proof._ The distance \\( \lvert y_1 - y_0 \rvert \\) is below \\( 2^{64} \\),
and so is \\( n \\): the product \\( p = \lvert y_1 - y_0 \rvert n \\) is below
\\( 2^{128} \\) and is exact in an unsigned 128-bit integer. Dividing it by \\(
d \\) gives \\( p = q d + r \\) with \\( 0 \le r \lt d \\), and \\( q \le \lvert
y_1 - y_0 \rvert \\) because \\( n \le d \\). For a rising slope the value is
\\( (y_0 + q) + r / d \\). For a falling one it is \\( (y_0 - q) - r / d \\),
which is \\( (y_0 - q - 1) + (d - r) / d \\) when \\( r \ne 0 \\). In both cases
the value is written \\( B + \rho' / d \\) with \\( B \\) its floor and \\( 0
\le \rho' \lt d \\), and \\( \lvert B \rvert \\) is below \\( 2^{65} \\). The
rounding is then read on \\( B \\) and \\( \rho' \\) as
[on 32 bits](interpolation.md#why-one-rounding-is-enough), by the rule of W1,
which compares \\( \rho' \\) with \\( d - \rho' \\) and so never doubles a
64-bit remainder. \\( \blacksquare \\)

The three callers divide the product in three ways, none of them a software
128-bit division:

- `Fx64::checked_lerp`: \\( d = 2^T \\), a shift; the remainder is the bits
  shifted out;
- `Dec64::checked_lerp`: \\( d = 10^T \\), by the reciprocal prepared at compile
  time;
- `checked_interp`: \\( d = x_1 - x_0 \\), the length of a segment of the table,
  known only when the program runs, by a reciprocal computed without a division
  ([Rounded division](division.md)). A segment can be as long as \\( 2^{64} - 1
  \\), from the smallest abscissa to the largest.

The properties of the 32-bit functions follow in the same way: the ends are
exact, the result is monotonic in the weight, and the mode applies to the value
and not to the step. The search of `checked_interp` is the same code.

## Limits

- The mathematical functions (square root, exponentials, logarithms, powers)
  exist for the 32-bit types only. Narrow a value, compute, and widen the
  result, when its range allows.
- There is no mixed-format product or quotient (`checked_mul_to`) on 64 bits:
  rescale an operand first. There is no reciprocal, and no decimal text of a
  binary value (`display`): convert to a `Dec64` and print that.
- A 128-bit division is a library routine on most processors, markedly slower
  than a 64-bit one. It is used by `Dec64` products (division by the constant
  \\( 10^D \\)), by both quotients and by the conversion to binary. `Fx64`
  products and the conversion to decimal shift instead.
- The 32-bit types keep their promise of 64-bit intermediates; the wider
  integers are used by the 64-bit types only.
