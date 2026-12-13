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

## Two formats into a third

`checked_mul_to` and `checked_div_to`, with their `saturating_` forms, take two
operands of different formats and give the result in a third, as for the 32-bit
types.

**W5 (mixed formats, rounded once).** With \\( S_a \\), \\( S_b \\) and \\( S_o
\\) the scales of the two operands and of the result,

\\[ a \times b \mapsto \rho\left(\frac{r_a r_b S_o}{S_a S_b}\right), \qquad a /
b \mapsto \rho\left(\frac{r_a S_o S_b}{r_b S_a}\right). \\]

The three scales are powers of the same base, so their ratio is one power \\(
B^e \\) of two or of ten, which multiplies the numerator when \\( e \ge 0 \\)
and the denominator otherwise. The result is the exact product or quotient
rounded once, whatever the three formats: within one step in a directed mode,
half a step in a nearest mode. There are four cases.

- _A product scaled up_ (\\( e \ge 0 \\)) is exact. If \\( r_a r_b \\) already
  leaves the `i64` range, so does its multiple; otherwise the multiple is at
  most \\( 2^{63} \cdot 2^{62} \\) or \\( 2^{63} \cdot 10^{18} \\), an exact
  `i128`, and is checked against the range.
- _A product scaled down_ divides \\( r_a r_b \\), at most \\( 2^{126} \\), by
  \\( 2^k \\) with \\( k \le 124 \\) (the shift of W1) or by \\( 10^k \\) with
  \\( k \le 36 \\). Up to \\( 10^{18} \\) that is the division of W2. Beyond,
  the divisor does not fit 64 bits, and the quotient is taken in two divisions
  (W6).
- _A quotient scaled up_ has the numerator \\( r_a B^e \\), with \\( B^e \\) up
  to \\( 2^{124} \\) or \\( 10^{36} \\). It can leave 127 bits. When \\( \lvert
  r_a \rvert B^e \ge 2^{127} \\), the quotient by \\( \lvert r_b \rvert \le
  2^{63} \\) is at least \\( 2^{64} \\) in magnitude: out of range in every
  mode, so the result is `None`, or the end of the range on the side of the
  sign, without a division. Otherwise the numerator is an exact `i128` and the
  division is that of W2.
- _A quotient scaled down_ divides \\( r_a \\) by \\( \lvert r_b \rvert B^k \\),
  up to \\( 2^{63} \cdot 2^{62} \\) or \\( 2^{63} \cdot 10^{18} \\): again a
  divisor beyond 64 bits, and two divisions (W6). The result is at most \\(
  \lvert r_a \rvert / 2 \\) in magnitude, so it always fits.

**W6 (a quotient in two divisions).** Let \\( n \ge 0 \\) and \\( d_1, d_2 \gt 0
\\) be integers. Divide twice:

\\[ n = q_1 d_1 + t_1, \quad 0 \le t_1 \lt d_1, \qquad q_1 = q d_2 + t_2, \quad
0 \le t_2 \lt d_2. \\]

Then \\( q \\) is the floor of \\( n / (d_1 d_2) \\), and the remainder of that
division is \\( t = t_2 d_1 + t_1 \\).

_Proof._ Substituting, \\( n = q d_1 d_2 + t_2 d_1 + t_1 \\), and \\( 0 \le t_2
d_1 + t_1 \le (d_2 - 1) d_1 + d_1 - 1 = d_1 d_2 - 1 \\). The quotient and the
remainder of a Euclidean division are unique. ∎

So a division by a 128-bit divisor that is a product of two 64-bit ones costs
two 64-bit divisors and no 128-bit one. The pair \\( (q, t) \\) is then rounded
against \\( d = d_1 d_2 \\) by the rule of W1, read on the magnitude \\( n \\)
of a value whose sign is known: the candidates are \\( q \\) and \\( q + 1 \\)
in magnitude; when \\( t \ne 0 \\), `Floor` takes \\( q + 1 \\) for a negative
value, `Ceil` for a positive one, `Trunc` never; a nearest mode compares \\( t
\\) with \\( d - t \\), and on a tie `NearestTiesAway` takes \\( q + 1 \\),
`NearestTiesEven` takes it when \\( q \\) is odd, `NearestTiesUp` for a positive
value. This is W1 for a positive value. For a negative one, \\( -(q + t / d) \\)
has the floor \\( -(q + 1) \\) and the ceiling \\( -q \\) when \\( t \ne 0 \\),
its distance to \\( -q \\) is \\( t / d \\), and of the two only one is even.

The three uses, with the bounds that keep every intermediate value in 128 bits:

| Operation              | \\( d_1 \\)                               | \\( d_2 \\)                                    | \\( t \lt d_1 d_2 \le \\)   |
| ---------------------- | ----------------------------------------- | ---------------------------------------------- | --------------------------- |
| `Dec64` product, down  | \\( 10^{18} \\), by a prepared multiplier | \\( 10^{k-18} \le 10^{18} \\), in the same way | \\( 10^{36} \lt 2^{120} \\) |
| `Fx64` quotient, down  | \\( \lvert r_b \rvert \le 2^{63} \\)      | \\( 2^k \le 2^{62} \\), a shift and a mask     | \\( 2^{125} \\)             |
| `Dec64` quotient, down | \\( \lvert r_b \rvert \le 2^{63} \\)      | \\( 10^k \le 10^{18} \\), by a multiplier      | \\( 2^{123} \\)             |

In the two quotients the dividend \\( \lvert r_a \rvert \\) has 64 bits, so the
first division is a 64-bit one.

```rust
use safenum::{Dec64, Fx64, Rounding};

// Metres with three digits by seconds with six, into a speed with nine.
let distance: Dec64<3> = "300000012.345".parse().unwrap();
let time: Dec64<6> = "86400.000000".parse().unwrap();
let speed: Dec64<9> = distance
    .checked_div_to(time, Rounding::NearestTiesEven)
    .unwrap();
assert_eq!(speed.to_string(), "3472.222365104");

// Two factors with eighteen digits into an integer: the step is 10^36.
let a: Dec64<18> = "1.5".parse().unwrap();
let p: Dec64<0> = a.checked_mul_to(a, Rounding::Floor).unwrap(); // 2.25
assert_eq!(p.to_string(), "2");

// 40 fractional bits by 20, into 32.
let x = Fx64::<40>::from_raw(3 << 39); // 1.5
let y = Fx64::<20>::from_raw(5 << 18); // 1.25
let z: Fx64<32> = x.checked_mul_to(y, Rounding::Floor).unwrap();
assert_eq!(z, Fx64::from_raw(15 << 29)); // 1.875
```

## Square root, reciprocal and hypotenuse

The three algebraic functions of the [precision contract](functions.md) are
correctly rounded on 64 bits as on 32: the result is the true value rounded
once. Their pages, [the square root](sqrt.md) and
[the reciprocal and the hypotenuse](recip-hypot.md), hold with the widths below.

**W7 (square root).** For \\( x \ge 0 \\) with raw integer \\( a \\), the raw
integer of the root is \\( \operatorname{round}_m(\sqrt{N}) \\) with \\( N = a S
\\). Here \\( N \lt 2^{63} \cdot 2^{62} = 2^{125} \\) in binary and \\( N \lt
2^{63} \cdot 10^{18} \lt 2^{123} \\) in decimal, an exact `u128`, and

\\[ \sqrt{N} \lt 2^{62.5}, \qquad \lceil 2^{62.5} \rceil = 6521908912666391107
\le 2^{63} - 1, \\]

so the root, even rounded up, is a valid raw integer: the only failure is a
negative input. The rounding is read on \\( q = \lfloor \sqrt{N} \rfloor \\) and
\\( \rho = N - q^2 \\) exactly as on 32 bits (exact when \\( \rho = 0 \\), above
the midpoint when \\( \rho \gt q \\), never a tie), and the three consequences
hold: squares come back exactly, the function is monotonic, directed results
bracket the root.

The kernel does not run the digit-by-digit loop of [the square root](sqrt.md) on
128 bits. A radicand of one word is the root of that word, by that loop. A
larger one is first shifted left by an even count \\( 2k \\) until its high word
is at least \\( 2^{62} \\); since \\( \lfloor \sqrt{N} \rfloor = \lfloor \lfloor
\sqrt{4^k N} \rfloor / 2^k \rfloor \\), the root of \\( N \\) is the root of the
shifted value shifted right by \\( k \\), and \\( \rho = N - q^2 \\) is then
formed with one multiplication.

**The step.** Let \\( b = 2^h \\) and \\( M = A b^2 + a_1 b + a_0 \\) with \\(
a_1, a_0 \lt b \\) and \\( A \ge b^2 / 4 \\). Let \\( s' = \lfloor \sqrt{A}
\rfloor \\), so that \\( s' \ge b / 2 \\), and \\( r' = A - s'^2 \le 2 s' \\).
Divide: \\( r' b + a_1 = 2 s' q + u \\) with \\( 0 \le u \lt 2 s' \\), and let
\\( s = s' b + q \\). Then

\\[ M - s^2 = (r' b + a_1 - 2 s' q) b + a_0 - q^2 = u b + a_0 - q^2. \\]

This is below \\( 2 s' b \le 2 s \\), since \\( u b + a_0 \le (2 s' - 1) b + b -
1 \\): hence \\( M \lt (s + 1)^2 \\). And \\( q \le b \\), since \\( r' b + a_1
\lt (2 s' + 1) b \\) and \\( 2 s' \ge b \\); so \\( (q - 1)^2 \lt b^2 \le 2 s' b
\\), which gives \\( q^2 \lt 2 s' b + 2 q - 1 = 2 s - 1 \\) and \\( M - s^2 \ge
-q^2 \gt -(2 s - 1) \\), hence \\( M \gt (s - 1)^2 \\). The root of \\( M \\) is
therefore \\( s \\) when \\( u b + a_0 \ge q^2 \\) and \\( s

- 1 \\) otherwise: one division and one comparison, with at most one correction.

The division is taken on the halves, \\( \lfloor (r' b + a_1) / 2 \rfloor = r' b
/ 2 + \lfloor a_1 / 2 \rfloor \\) by \\( s' \\): the quotient is the same, and
\\( u \\) is twice the remainder plus the low bit of \\( a_1 \\). The halved
dividend is below \\( b^2 \\), so it fits one word of \\( 2 h \\) bits.

The step is used twice. With \\( h = 32 \\) (`isqrt_normalized`), \\( A \\) is
the high word of the shifted radicand and the division is one of 64 bits by a
divisor in \\( [2^{31}, 2^{32}) \\). The root of \\( A \\) is the step with \\(
h = 16 \\) (`isqrt_rem_word`), whose division is one of 32 bits, from the root
of the high half of \\( A \\), by the sixteen steps of the digit-by-digit loop
on 32 bits (`isqrt_rem_half`). No operation is a division of 128 bits, and none
runs on the whole width except the shifts, the comparison and the product that
gives \\( \rho \\). No value of the code exceeds its type: \\( q \le b \\), \\(
u \lt 2 b \\), and \\( s = b^2 \\) is reached only with \\( q = b \\), when \\(
u = a_1 \lt b \\) makes the comparison fail and one is taken off. The operations
whose bound rests on the quotient (the halved dividend, \\( q s' \\), the
remainder, the square of the root) are written in their wrapping form, since no
solver follows a bound through a division: that they do not wrap is this
paragraph, checked by the tests and, on bounded radicands, by the harnesses that
compare the root with its definition.

The time depends on the input: a radicand of one word costs its loop, of \\(
\lceil b / 2 \rceil \\) steps for \\( b \\) bits, and a larger one costs sixteen
steps and two divisions, the 64-bit one being a library routine on a 32-bit
processor.

**W8 (reciprocal).** The raw integer of \\( 1 / x \\) is \\( \rho(S^2 / a) \\).
The numerator is a constant of the format, \\( S^2 \le 2^{124} \\) in binary and
\\( S^2 \le 10^{36} \lt 2^{120} \\) in decimal, and the divisor \\( \lvert a
\rvert \le 2^{63} \\): the division of W2, with the sign carried by the
numerator. `None` for zero and for a result out of range; whether a reciprocal
fits does not depend on the mode, as on 32 bits.

**W9 (hypotenuse).** The raw integer is \\( \operatorname{round}_m(\sqrt{a^2 +
b^2}) \\): the scale cancels. Each square is at most \\( 2^{126} \\), so the sum
is at most \\( 2^{127} \\) and fits an unsigned 128-bit integer, and its root is
at most \\( 2^{63.5} \\). `None` is returned when the rounded root exceeds \\(
2^{63} - 1 \\); the check is on the rounded result, so a length just above the
largest value succeeds with `Floor` and fails with `Ceil`.

```rust
use safenum::{Dec64, Fx64, Rounding};

let two: Dec64<12> = "2".parse().unwrap();
let lo = two.checked_sqrt(Rounding::Floor).unwrap();
let hi = two.checked_sqrt(Rounding::Ceil).unwrap();
assert_eq!(lo.to_string(), "1.414213562373");
assert_eq!(hi.to_string(), "1.414213562374");

let three: Dec64<12> = "3".parse().unwrap();
let third = three.checked_recip(Rounding::Ceil).unwrap();
assert_eq!(third.to_string(), "0.333333333334");

let q = |i| Fx64::<32>::checked_from_int(i).unwrap();
assert_eq!(q(3).checked_hypot(q(4), Rounding::NearestTiesEven), Some(q(5)));
```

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

- The exponentials, the logarithms, the powers, the sine, the cosine and the
  arctangent exist on 64 bits, with their own kernels and bounds:
  [The 64-bit exponentials](wide-exp.md), [The 64-bit logarithms](wide-log.md),
  [The 64-bit powers](wide-pow.md), [The 64-bit sine and cosine](wide-trig.md)
  and [The 64-bit arctangent](wide-atan.md).
- The square root and the hypotenuse run up to 64 iterations, one per bit of the
  root, the 32 lower ones on 128-bit integers. On a 32-bit processor that is
  about four times the cost of the 32-bit function
  ([What an operation costs](../guide/cost.md)).
- A division of 128 bits is done with a reciprocal of the divisor, by
  multiplications ([Rounded division](division.md)): prepared at compile time
  for the constant \\( 10^D \\) of the `Dec64` products and of the conversion to
  binary, computed at run time for the quotients and the reciprocal. `Fx64`
  products and the conversion to decimal shift instead.
- The 32-bit types keep their promise of 64-bit intermediates; the wider
  integers are used by the 64-bit types only.
