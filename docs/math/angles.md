# Degrees and radians

`checked_to_degrees` and `to_radians` multiply an angle by \\( 180 / \pi \\) and
by \\( \pi / 180 \\). Both are correctly rounded: the result is the exact
product, rounded once with the requested mode, for every input of the four
types. They stand with the algebraic functions of the
[precision contract](functions.md), for a reason of their own, given below.

```rust
use safenum::{Dec32, Rounding};

let quarter: Dec32<4> = "90".parse().unwrap();
// pi / 2 = 1.57079632...
assert_eq!(quarter.to_radians(Rounding::Floor).to_string(), "1.5707");
assert_eq!(quarter.to_radians(Rounding::Ceil).to_string(), "1.5708");
// 1 radian = 57.29577951... degrees
let one: Dec32<4> = "1".parse().unwrap();
assert_eq!(one.checked_to_degrees(Rounding::NearestTiesEven).unwrap().to_string(), "57.2958");
```

## The raw integers

Let \\( x = a / S \\) with raw integer \\( a \\) and scale \\( S \\), and let
\\( c \\) be one of the two factors. The result has the format of the input, so
its raw integer is

\\[ \operatorname{round}_m (c \cdot a). \\]

The scale has left the formula: the same integer computation serves every `D`
and every `F`, and only the width of \\( a \\) matters.

The product by \\( \pi / 180 \\) is smaller than \\( a \\) in magnitude, so
`to_radians` always fits and has no checked form. The product by \\( 180 / \pi
\approx 57.3 \\) leaves the range for an angle beyond \\( 1/57.3 \\) of it:
`checked_to_degrees` returns `None` and `saturating_to_degrees` clamps.

## No product is on a boundary

A rounding boundary is an integer (for the directed modes) or the middle of two
integers (for the nearest modes). Both are rational, and \\( c \\) is not, so
for \\( a \ne 0 \\) the product \\( c \cdot a \\) is never on a boundary. Two
consequences:

- the three nearest modes return the same value, since there is no tie to break;
- `Floor` and `Ceil` differ by exactly one step, and zero is the only angle
  whose conversion is exact.

It also means the question "on which side of the boundary?" always has an
answer, and a good enough approximation of \\( c \\) finds it.

## How close a product comes

The library holds \\( K = \operatorname{round}(c \cdot 2^s) \\) and computes \\(
a K \\) exactly, on integers. With \\( e = |K - c \cdot 2^s| \le 1/2 \\),

\\[ \left| \frac{a K}{2^s} - c \cdot a \right| = \frac{e |a|}{2^s}. \\]

Rounding \\( a K / 2^s \\), which is an exact shift, gives the rounding of \\( c
\cdot a \\) as soon as this error is smaller than the distance \\( \delta \\)
from \\( c \cdot a \\) to the nearest boundary. That distance is half the
distance from \\( 2 c \cdot a \\) to the nearest integer. For \\( |a| \\) up to
a bound \\( A \\), the smallest such distance is reached at a denominator of a
convergent of the continued fraction of \\( 2c \\): the best rational
approximations of a number are its convergents. `checks/consts/gen.py` expands
the continued fraction with 250 digits and finds:

| Factor            | \\( A \\)      | closest \\( a \\)   | \\( \delta \\)     | \\( s \\) | error at most      |
| ----------------- | -------------- | ------------------- | ------------------ | --------- | ------------------ |
| \\( 180 / \pi \\) | \\( 2^{31} \\) | 196690291           | \\( 2^{-32.13} \\) | 88        | \\( 2^{-59.42} \\) |
| \\( \pi / 180 \\) | \\( 2^{31} \\) | 602268683           | \\( 2^{-35.38} \\) | 88        | \\( 2^{-58.74} \\) |
| \\( 180 / \pi \\) | \\( 2^{63} \\) | 3601063869239097697 | \\( 2^{-65.58} \\) | 128       | \\( 2^{-67.97} \\) |
| \\( \pi / 180 \\) | \\( 2^{63} \\) | 3211789439615476321 | \\( 2^{-64.73} \\) | 128       | \\( 2^{-67.19} \\) |

In each row the error is below \\( \delta \\), by a factor of more than five on
64 bits and of \\( 2^{23} \\) on 32 bits: the computed product and the exact one
lie strictly between the same two boundaries, and the result is correctly
rounded. The error column uses the distance \\( e \\) of each stored factor, not
the bound \\( 1/2 \\). `just consts-check` computes the table again and fails if
a factor in `src/angle.rs` differs or if an error comes within a factor of four
of its \\( \delta \\).

The 64-bit rows show how much of \\( c \\) is needed: 128 fraction bits are
enough, and 64 more would change no result.

## The computation

On 32 bits, \\( K < 2^{94} \\) is held in two words. The magnitude of \\( a \\)
times the low word is a 96-bit product; its high part is added to the product by
the high word, which stays below \\( 2^{62} \\). The integer part and the first
fraction bit are read from that sum.

On 64 bits, \\( K < 2^{134} \\) is held in three words, and the product is
formed word by word, each taking the carry of the one below. The top word of \\(
180 / \pi \\) is 57, the integer part of the factor; that of \\( \pi / 180 \\)
is zero.

The computed product lies strictly between the same two boundaries as the exact
one, so it is neither an integer nor a middle either. Nothing below the first
fraction bit is looked at: a directed mode takes the integer part or the next
integer by the sign alone, and a nearest mode by that one bit. Zero is returned
as it is.

The magnitude is rounded and the sign restored, so the conversion is odd: the
opposite angle gives the opposite result, with `Floor` and `Ceil` exchanged.

## Cost

From 20 to 35 instructions on 32 bits and from 55 to 80 on 64 bits on the
Cortex-M4 reference target: multiplications and shifts only, no division. See
[What an operation costs](../guide/cost.md).
