# Sine and cosine

`sin` and `cos` take an angle in radians, on both types. They are faithful
functions of the [precision contract](functions.md), and this page follows its
four parts: the stated bound, its derivation, the measured worst case, and the
tests that enforce it.

```rust
use safenum::{Dec32, Rounding};

let x: Dec32<4> = "1".parse().unwrap();
// sin(1) = 0.84147098... and cos(1) = 0.54030230...
assert_eq!(x.sin(Rounding::Floor).to_string(), "0.8414");
assert_eq!(x.sin(Rounding::Ceil).to_string(), "0.8415");
assert_eq!(x.cos(Rounding::NearestTiesEven).to_string(), "0.5403");
// The sine is odd and the cosine even, in every mode.
let m = x.checked_neg().unwrap();
assert_eq!(m.sin(Rounding::Floor).to_string(), "-0.8415");
assert_eq!(m.cos(Rounding::Floor), x.cos(Rounding::Floor));
```

Both functions return a value, not an `Option`: the result is within one in
magnitude, and one is a value of every format.

## The stated bound

Let \\( y \\) be the true result in steps of the format (the true raw value, a
real number), and \\( r \\) the raw value returned. With \\( \eta = 2^{-25} \\):

| Mode    | Guarantee                                           |
| ------- | --------------------------------------------------- |
| nearest | \\( \lvert r - y \rvert \le \tfrac{1}{2} + \eta \\) |
| `Floor` | \\( r \le y \\) and \\( y - r < 1 + 2\eta \\)       |
| `Ceil`  | \\( r \ge y \\) and \\( r - y < 1 + 2\eta \\)       |

`Trunc` is `Floor` for a positive true result and `Ceil` for a negative one. The
bound derived below is smaller, \\( \eta \le 2^{-57} S \\) with \\( S \\) the
scale, at most \\( 2^{-27} \\); the stated value is the one common to the
faithful functions.

**The small formats.** Where the scale is at most \\( 2^{16} \\), that is in
`Fx32<F>` for \\( F \le 16 \\) and in `Dec32<D>` for \\( D \le 4 \\), the same
table holds with \\( \eta = 2^{-19} \\). Such a format has few fraction bits, so
its result needs fewer bits of the sine: these formats are served by
[a shorter kernel](#the-short-kernel), with the derived bound \\( \eta \le
2^{-35} S \\), which costs about a third less. The bound is still far within the
\\( 2^{-16} \\) that the [precision contract](functions.md) allows. Every other
property of this page holds in these formats as in the others.

**Exact points.** \\( \sin 0 = 0 \\) and \\( \cos 0 = 1 \\) in every mode. No
other argument has a representable result, nor one halfway between two values:
the sine and the cosine of a rational \\( x \ne 0 \\) are irrational (they are
even transcendental, by the theorem of Lindemann and Weierstrass).

**The range.** In every mode, \\( \lvert r \rvert \le S \\): no result is above
one in magnitude. For the sine, \\( \lvert r \rvert \le \lvert a \rvert \\) with
\\( a \\) the raw argument: the result is never larger than the angle.

**The sign.** The returned value never has the sign opposite to the true one. A
true result just above zero gives 0 under `Floor` and 1 under `Ceil`, never a
negative value, however close the argument is to a multiple of \\( \pi / 2 \\).

**Symmetry.** \\( \cos(-x) = \cos x \\) in every mode. \\( \sin(-x) \\) is the
opposite of \\( \sin x \\) computed in the mirrored mode: `Floor` for `Ceil` and
`Ceil` for `Floor`; `Trunc` and the nearest modes give the opposite value.

**Beside zero.** While \\( \lvert x \rvert < \pi / 4 \\), the sine is computed
from the argument itself, which is exact. The results beside zero are correctly
rounded: for one raw step, \\( \sin \\) returns the argument itself, or one step
less in magnitude in the mode that rounds toward zero, and \\( \cos \\) returns
one, or one step less under `Floor` and `Trunc`.

## The method

Let \\( a \\) be the raw argument and \\( S \\) the scale, so \\( x = a / S \\).
The argument is counted in quarter turns:

\\[ \lvert x \rvert \cdot \frac{2}{\pi} = q + g, \qquad q \text{ an integer},
\quad \lvert g \rvert \le \tfrac{1}{2}. \\]

1. **Reduction.** The constant \\( 2 / (\pi S) \\) is stored on 128 bits,
   rounded down: one constant in binary, where the scale is a shift, and ten in
   decimal. The product with \\( \lvert a \rvert \\) is exact on 192 bits; it is
   split into the nearest integer \\( q \\) and the rest \\( g \\), kept with
   128 fractional bits. There is no division.
2. **Quadrant.** The cosine is the sine a quarter turn further, so \\( q \\) is
   increased by one for the cosine. The result is then, by \\( q \\) modulo 4,
   \\( \sin \theta \\), \\( \cos \theta \\), \\( -\sin \theta \\) or \\( -\cos
   \theta \\), with \\( \theta = \pi g / 2 \\), \\( \lvert \theta \rvert \le \pi
   / 4 \\). The sign of \\( g \\) and that of \\( x \\) change the sign of a
   sine.
3. **Kernel.** With \\( z = g^2 \le 1/4 \\), the magnitude is a leading term
   minus a positive correction:

   \\[ S \cos \theta = S - S z B(z), \qquad S \sin \theta = b - b z A(z), \quad
   b = S \tfrac{\pi}{2} \lvert g \rvert. \\]

   \\( A \\) and \\( B \\) are the Taylor series in \\( z \\), with alternating
   signs, cut after 9 and 10 terms and evaluated by Horner's rule on 64 bits.
   \\( g \\) is first normalised, so that it keeps 64 significant bits however
   small it is. The leading term of the cosine is exact. That of the sine is the
   raw argument itself when \\( q = 0 \\), since then \\( b = \lvert a \rvert
   \\) exactly; otherwise it is a product by \\( \pi / 2 \\) on 64 bits. Up to
   the scale \\( 2^{16} \\) the same expressions are computed by
   [the short kernel](#the-short-kernel).
4. **Interval and rounding.** The kernel returns three values in units of \\(
   2^{-62} \\) of a step: a lower end, a best value and an upper end of the
   magnitude. `Floor` rounds the lower end down, `Ceil` rounds the upper end up
   and a nearest mode rounds the best value, after the mode is mirrored for a
   negative result. The correction is positive, so the upper end is at most the
   leading term.

## The derivation

A unit is \\( 2^{-62} \\) of a step.

**The reduction.** The stored constant is below the true one by less than \\(
2^{-128} \\) of its unit, and \\( \lvert a \rvert \\) is shifted to at most \\(
2^{63} \\): the count of quarter turns is below the true one by less than \\(
2^{-97} \\), in every format. The derivative of the result in \\( g \\) is at
most \\( S \pi / 2 \\) steps, so the reduction moves the result by less than \\(
2^{-97} \cdot 2^{30} \cdot 1.58 \cdot 2^{62} < 0.06 \\) unit.

**The sign.** The reduction could give the wrong sign to \\( g \\) only if the
argument were within \\( 2^{-97} \\) quarter turn of a multiple of \\( \pi / 2
\\). The closest approach of a raw value to a non-zero multiple of \\( \pi / 2
\\), over the 41 formats, is \\( \lvert g \rvert = 2^{-36.2} \\) (`Fx32<24>` to
`Fx32<26>`; the raw value 395 303 839 in `Fx32<24>` is \\( 15 \pi / 2 \\) within
\\( 2^{-35.5} \\) radian). The closest raw value of each format is found with
the continued fraction of \\( 2 / (\pi S) \\) and listed in the unit tests. So
the sign of \\( g \\), and with it the sign of the result, is always the true
one.

**The polynomials.** The first term left out is \\( (\pi / 2)^{22} z^{10} / 22!
< 2^{-75} \\) for the cosine and \\( (\pi / 2)^{20} z^{9} / 21! < 2^{-70} \\)
for the sine: below \\( 2^{-8} \\) of a unit of the polynomial, \\( 2^{-62} \\).
The coefficients are rounded to that unit and each Horner step truncates one
product; the steps are scaled by \\( z \le 1/4 \\), so the sum of these errors
is below \\( (1 + 1/2)(1 + 1/4 + 1/16 + \dots) = 2 \\) units; the truncation of
\\( z \\) to \\( 2^{-64} \\) and the term left out bring it to 2.1. No step
underflows: the coefficients decrease, so a partial sum is at most its first
coefficient and the product subtracted from the previous one is smaller (a proof
harness checks this for every \\( z \\)). \\( B \ge 1.17 \\) and \\( A \ge 0.39
\\): the relative error is below \\( 2^{-61.1} \\) and \\( 2^{-59.6} \\).

**The correction.** \\( g \\) is truncated to 64 significant bits (relative
error \\( 2^{-63} \\)) and \\( z \\) to the high half of its square (\\( 2^{-61}
\\) in all). The product of \\( z \\) by the polynomial keeps its high half, at
least \\( 2^{60.2} \\) for the cosine and \\( 2^{58.6} \\) for the sine. In all,
the correction has a relative error below

\\[ 2^{-61} + 2^{-61.1} + 2^{-60.2} < 2^{-59} \quad \text{(cosine)}, \qquad
2^{-61} + 2^{-59.6} + 2^{-58.6} + 2^{-60.9} < 2^{-57.4} \quad \text{(sine)}, \\]

the last term of the sine being the error of its leading term \\( b \\). The
final shifts truncate less than 1.25 units and the reduction adds 0.04. The code
takes \\( 2^{-56} \\) of the correction plus two units.

**The leading term of the sine**, when it is not exact: the product of \\( g \\)
(\\( 2^{-63} \\)) by \\( \pi / 2 \\) rounded to 64 bits (\\( 2^{-63.6} \\))
keeps its high half, at least \\( 2^{61.65} \\): a relative error below \\(
2^{-60.9} \\). The shift truncates less than one unit and the reduction adds
0.06. The code takes \\( 2^{-58} \\) of the term plus two units.

**The result.** In units divided by the scale, that is relative to one: the
cosine has a correction of at most \\( 1 - \cos(\pi / 4) = 0.293 \\), so an
error below \\( 0.293 \cdot 2^{62 - 59} = 2.4 \\); the sine has a leading term
of at most \\( \pi / 4 \\) and a correction of at most \\( 0.079 \\), so an
error below \\( 0.786 \cdot 2^{62 - 60.9} + 0.079 \cdot 2^{62 - 57.4} = 3.6 \\).
The absolute terms add at most 2.4 units, which count in full only in the
formats with a scale of one. The best value is therefore within 8 units of the
true one relative to one; the bound used is 32 units, \\( 2^{-57} S \\) steps:

\\[ \eta \le 2^{-57} \cdot 2^{30} = 2^{-27}. \\]

**The interval.** Its ends are the best value moved by the allowances above: \\(
2^{-56} \\) of the correction, \\( 2^{-58} \\) of an inexact leading term, and
four units. The largest case is the cosine, \\( 0.293 \cdot 2^{-56} S \\) steps
on each side, so the width is below \\( 2^{-56.7} S \\) steps plus eight units,
at most \\( 2^{-26.7} \\) step, within \\( 2 \eta \\). Since the true magnitude
is inside the interval, a directed mode never returns a value on the wrong side.

**The range.** The upper end is at most the leading term, plus the allowance of
that term when it is inexact. For the cosine the term is \\( S \\), so `Ceil`
returns at most \\( S \\). For the sine with \\( q = 0 \\) the term is \\(
\lvert a \rvert \\). With \\( q \ge 1 \\) the argument is above \\( \pi / 4 \\)
and its sine is below it by more than \\( 0.07 S \\) steps, far more than the
width of the interval.

## The short kernel

One step of a format of scale \\( S \le 2^{16} \\) is at least \\( 2^{-16} \\),
so an error of \\( 2^{-35} \\) relative to one is at most \\( 2^{-19} \\) of a
step. The formats `Fx32<F>` up to \\( F = 16 \\) and `Dec32<D>` up to \\( D = 4
\\) take a kernel that computes the same two expressions,

\\[ S \cos \theta = S - S z B(z), \qquad S \sin \theta = b - b z A(z), \\]

to that precision, with multiplications of 32 bits by 32 bits:

- \\( g \\) is taken in units of \\( 2^{-64} \\) and is not normalised: the
  error allowed is absolute, not relative to \\( g \\);
- the high half of a product of two 64-bit words is the sum of three products of
  their halves. The product of the two low halves is left out, and the two cross
  products are truncated: the sum is the true high half, less at most two;
- \\( B \\) is cut after 6 terms and \\( A \\) after 5, and \\( z \\) is given
  to Horner's rule in units of \\( 2^{-32} \\), so that a step is two products
  of 32 bits.

The reduction, the quadrant, the exact leading terms and the rounding of the
interval are those of the method above.

**The derivation.** A unit is \\( 2^{-62} \\) relative to one; the result in
steps is \\( S \\) times that.

- _The square._ The truncation of \\( g \\) lowers \\( g^2 \\) by less than \\(
  2 g \cdot 2^{-64} \le 2^{-64} \\), and the three products by less than three
  more: \\( z \\) in units of \\( 2^{-64} \\) is below \\( g^2 \\) by less than
  4, that is one unit. Cut to \\( 2^{-32} \\) for the polynomial, it is below
  \\( g^2 \\) by less than \\( 2^{-32} + 2^{-62} \\).
- _The polynomials._ The derivative of \\( B \\) is at most its second
  coefficient, 0.2537, and that of \\( A \\) at most 0.0507: the cut of \\( z
  \\) moves \\( B \\) by less than \\( 2^{28.03} \\) units and \\( A \\) by less
  than \\( 2^{25.70} \\). The series alternate with decreasing terms, so the
  terms left out weigh less than the first of them: \\( (\pi / 2)^{14} z^6 / 14!
  < 2^{-39.2} \\) for the cosine and \\( (\pi / 2)^{12} z^5 / 13! < 2^{-34.7}
  \\) for the sine, that is \\( 2^{22.8} \\) and \\( 2^{27.3} \\) units. The
  rounded coefficients and the truncated steps add less than 2 units, as in the
  full kernel. In all, \\( B \\) is within \\( 2^{28.07} \\) units and \\( A \\)
  within \\( 2^{27.72} \\).
- _The correction of the cosine._ \\( z B \\) carries the error of \\( B \\)
  times \\( z \le 1/4 \\), that of \\( z \\) times \\( B \le 1.24 \\), and three
  units of its product: less than \\( 2^{26.07} + 5 < 2^{26.1} \\) units. The
  product by \\( S \\) is exact, and so is the leading term.
- _The sine._ \\( t = \pi g / 2 \\) is within 4 units: 0.4 from \\( g \\), 0.3
  from the rounded constant, 3 from the product. \\( z A \\) is within \\(
  2^{25.72} + 5 \\) units as above, and the correction \\( t \cdot z A \\), with
  \\( t \le 0.786 \\) and \\( z A \le 0.11 \\), within \\( 0.786 (2^{25.72} + 5)
  - 0.44 + 3 < 2^{25.4} \\). The leading term is exact when \\( q = 0 \\);
    otherwise it is \\( t S \\), within 4 units for each unit of the scale.
- _The reduction_ moves the result by less than \\( 2^{-34} \\) unit.

The best value is therefore within \\( 2^{26.1} \\) units of the true one,
relative to one. The code allows \\( 2^{27} \\) units for each unit of the scale
on the correction, and four more on a computed leading term:

\\[ \eta \le 2^{27 - 62} S = 2^{-35} S \le 2^{-19}. \\]

**The interval.** Each end is the best value moved by that allowance, so the
true value is inside, and an end is away from it by less than \\( (2^{27} + 4 +
2^{26.1}) S < 2^{28} S \\) units, that is \\( 2^{-34} S \le 2^{-18} = 2 \eta \\)
of a step. The upper end is cut at an exact leading term as in the full kernel,
so the range, the sign and the results beside zero are those stated above: for
one raw step the sine is the argument, or one step less toward zero, and the
cosine is one, or one step less under `Floor` and `Trunc`.

**The threshold.** \\( 2^{16} \\) is a choice. The same kernel would give \\(
2^{-16} \\) of a step at the scale \\( 2^{19} \\), the limit of the contract; at
\\( 2^{16} \\) it keeps a factor of eight below that limit and serves the most
common binary format, `Fx32<16>`. A wider kernel for the formats in between
would need its own derivation and its own tests.

## Directed modes near a representable value

The contract allows a directed mode to return the next value outward when the
true result lies within \\( 2\eta \\) of a representable value. A nearest mode
has the same freedom within \\( \eta \\) of the middle between two values, where
either neighbour is within \\( \tfrac{1}{2} + \eta \\).

**By chance, in the finest formats.** The interval is about \\( 2^{-56.7} S \\)
steps wide at most: \\( 2^{-26.7} \\) in `Fx32<30>`, \\( 2^{-40.7} \\) in
`Fx32<16>`. In `Fx32<30>` the cosine of the raw argument 791 898 973 is 794 722
457.000 000 002 5 steps: `Floor` returns 794 722 456, a correct lower bound one
step below the best one. In the other direction, the sine of the raw argument
880 035 395 is 784 766 458.999 999 999 0 steps, and `Ceil` returns 784 766 460.
A search over every positive argument of `Fx32<30>`, \\( 2^{31} \\) values,
found 8 such cases for the two functions together. A unit test pins these two.
The same search found one argument where the nearest modes take the further
neighbour: the cosine of the raw argument 2 030 272 424 is -337 806 298.500 000
000 06 steps, and the three nearest modes return -337 806 298, at \\(
\tfrac{1}{2} + 2^{-33.9} \\) of the true value.

**More often, in the small formats.** The interval of the short kernel is \\(
2^{-34} S \\) steps wide at most: \\( 2^{-18} \\) in `Fx32<16>`. The two kernels
were compared on every positive argument of `Fx32<16>`, \\( 2^{31} \\) values,
where the full kernel is correctly rounded but for a handful of arguments. The
short one returns the next value outward under `Floor` for 4 081 sines and 4 008
cosines, under `Ceil` for 4 009 and 4 110, and the further neighbour in a
nearest mode for 210 and 227: one argument in 500 000 for a directed mode, one
in ten million for a nearest one. In `Dec32<4>` the counts are 620 and 624, 619
and 606, 37 and 34. Three of these arguments are pinned by a unit test. In
`Fx32<16>` the sine of the raw argument 510 752 is 65 415.999 999 12 steps:
`Floor` returns 65 415 and `Ceil` 65 417. In `Dec32<4>` the sine of the raw
argument 5 646 032 is -7 729.500 000 02 steps, and the three nearest modes
return -7 729.

**Not beside the fixed values.** In the full kernel the interval is relative to
the correction and to the leading term, not to one. Beside zero the leading term
of the sine is exact, and the results are correctly rounded. Beside a multiple
of \\( \pi / 2 \\) the result that is close to zero is known to \\( 2^{-58} \\)
of the reduced argument plus four units of the kernel, far below one step of the
result (a relative \\( 2^{-48} \\) at the closest approach in `Fx32<24>`), and
the result that is close to one stays strictly below one: `Ceil` returns one,
`Floor` one step less. The short kernel has an absolute allowance, \\( 2^{-35} S
\\) of a step on each side, and keeps the same results at these points: its
upper end is cut at the exact leading term, and beside a multiple of \\( \pi / 2
\\) the result that is close to zero is far less than one step, of the true
sign.

## One reduction for both: `sin_cos`

`sin_cos` returns the sine and the cosine of one angle, in that order. The
reduction is done once and the kernel is applied to the same \\( q \\) and \\( g
\\) for each: the two values are those of `sin` and `cos`, bit for bit, in every
mode, and every property of this page holds for each.

```rust
use safenum::{Fx32, Rounding};

let x = Fx32::<16>::from_raw(123_456);
let (sin, cos) = x.sin_cos(Rounding::NearestTiesEven);
assert_eq!(sin, x.sin(Rounding::NearestTiesEven));
assert_eq!(cos, x.cos(Rounding::NearestTiesEven));
```

## Angles in turns

`sin_turns`, `cos_turns` and `sin_cos_turns` take the angle in turns: they
return \\( \sin(2 \pi x) \\) and \\( \cos(2 \pi x) \\). A phase accumulator, an
encoder count or a fraction of a period is such an angle, and its reduction
needs no approximation of \\( \pi \\).

```rust
use safenum::{Dec32, Rounding};

let d = |s: &str| s.parse::<Dec32<6>>().unwrap();
// An eighth of a turn: 0.70710678...
assert_eq!(d("0.125").sin_turns(Rounding::Floor), d("0.707106"));
assert_eq!(d("0.125").cos_turns(Rounding::Ceil), d("0.707107"));
// The quarter turns are exact, in every mode.
assert_eq!(d("0.25").sin_cos_turns(Rounding::Floor), (d("1"), d("0")));
assert_eq!(d("0.5").sin_cos_turns(Rounding::Ceil), (d("0"), d("-1")));
// A whole number of turns changes nothing.
assert_eq!(
    d("1000.125").sin_turns(Rounding::Floor),
    d("0.125").sin_turns(Rounding::Floor)
);
```

**The reduction.** The angle is \\( 4 \lvert a \rvert / S \\) quarter turns, a
rational number.

- In binary, \\( S = 2^F \\): the count \\( q \\) and the rest \\( g \\) are
  bits of \\( 4 \lvert a \rvert \\). The reduction is exact.
- In decimal, the whole turns are removed by the remainder of \\( \lvert a
  \rvert \\) by \\( S \\), which is exact, and the quarters by two comparisons.
  What is left is \\( t / S \\) quarter turn with \\( 0 \le t < S \\). If \\( t
  = 0 \\) the rest is zero, exactly. Otherwise \\( t / S \\) is the product of
  \\( t \\) by \\( \lfloor 2^{128} / S \rfloor \\), one constant per scale: it
  is below the true quotient by less than \\( 2^{-98} \\), and never zero.

So the rest is zero exactly when the angle is a whole number of quarter turns,
and elsewhere its error is at most that of an angle in radians, \\( 2^{-97} \\).
The sign of \\( g \\) is the true one: the true rest is a multiple of \\( 1 / S
\\), so it is zero, one half, or more than \\( 2^{-31} \\) away from both. At
one half the two signs describe the same angle.

**Exact points.** At a whole number of quarter turns the result is 0, 1 or -1
and is returned without the kernel, in every mode. No other angle has a
representable result, nor one halfway between two values. By Niven's theorem,
the sine of a rational number of turns is rational only when it is 0, \\( \pm
\tfrac{1}{2} \\) or \\( \pm 1 \\), and the values \\( \pm \tfrac{1}{2} \\) are
taken at twelfths of a turn only: the denominator of such an angle is a multiple
of 3, which no binary and no decimal scale is. Every other result is irrational.

**The bound.** Elsewhere the kernel is that of the angle in radians, the short
one up to the scale \\( 2^{16} \\), on a rest with a smaller error, with the
leading term of the sine always computed (the general case of the derivation).
The stated bounds, the derived bounds \\( \eta \le 2^{-57} S \\) and \\( \eta
\le 2^{-35} S \\), the range \\( \lvert r \rvert \le S \\), the sign and the
symmetries hold as above. The property that the sine does not exceed its
argument is one of radians and does not apply.

**Periodicity.** `sin_cos_turns` of \\( x + n \\) is that of \\( x \\), bit for
bit, for every integer \\( n \\) such that both are values of the format (in
decimal, on the same side of zero). In a binary format with two fraction bits or
more, `cos_turns` of \\( x \\) is `sin_turns` of \\( x + \tfrac{1}{4} \\), bit
for bit.

**Cost.** The binary reduction is two shifts in place of two products. The
decimal one is a division of 32 bits by the scale and two products. The
constants are ten more 128-bit inverses: 160 bytes.

## Measured worst case

Against a reference computed with 256 fractional bits, on the sample of the unit
test (another sample can give a slightly different worst case, within the
derived bound):

| Quantity                            | Derived bound            | Measured worst case    | Sample                                                                                                                                     |
| ----------------------------------- | ------------------------ | ---------------------- | ------------------------------------------------------------------------------------------------------------------------------------------ |
| Result, reduction included          | 32 units                 | 0.77 unit              | every format above the scale \\( 2^{16} \\): the raw values closest to a multiple of \\( \pi / 2 \\), fixed fractions of a turn, 80 random |
| Width of the interval               | 64 units                 | within                 | the same sample                                                                                                                            |
| Result of the short kernel          | \\( 2^{26.1} \\) units   | \\( 2^{25.9} \\) units | every format up to the scale \\( 2^{16} \\): the same sample, and 6 000 random arguments in each of five formats                           |
| Width of the interval, short kernel | \\( 2^{28} + 8 \\) units | within                 | the same sample                                                                                                                            |

A unit is \\( 2^{-62} \\) relative to one. An error of one unit is \\( 2^{-32}
\\) of a step in the finest format, and \\( 2^{25.9} \\) units are \\( 2^{-20.1}
\\) of a step in `Fx32<16>`.

## Cost

Two 64-bit by 64-bit products for the reduction, one square, 9 or 10 products in
the polynomial, and for the leading term and the correction two more for the
cosine, five or seven for the sine: 15 to 19 in all. Each is four 32-bit by
32-bit multiplications. There is no division and no loop that depends on the
argument. The constants are eleven 128-bit inverses of \\( \pi \\), 19
coefficients and \\( \pi / 2 \\): 336 bytes.

The short kernel replaces everything after the reduction: three 32-bit
multiplications for the square, two for each of the 6 or 5 steps of the
polynomial, three for the correction of the cosine and nine for that of the sine
and its leading term, and one or two products by the scale. On the measured
target a sine of `Fx32<16>` takes about 320 instructions in the mean, 370 at
most, where the full kernel takes about 490 and 610
([What an operation costs](../guide/cost.md)). It adds no constant: it reads the
first coefficients of the same tables.

Monotonicity is not claimed for these functions.

## Checked by

- Unit tests in `src/trig.rs`: every constant is recomputed by the reference
  (`tables_are_the_documented_values`); `polynomial_alternates` and
  `reduction_splits_the_product` check the two steps;
  `kernel_contains_the_true_value` asserts that the interval contains the true
  value, and the measurements above against their bounds, for each kernel;
  `zero_is_exact`, `rounds_once_in_every_mode` and
  `fine_formats_round_once_in_every_mode` (one column per mode, both signs, for
  the short kernel and for the full one),
  `beside_zero_the_results_are_correctly_rounded`,
  `beside_a_quarter_turn_the_sine_stays_below_one` and `never_above_one` cover
  the fixed properties.
- The short kernel, in `src/trig.rs`: `high3_is_the_high_half_less_at_most_two`
  and `short_polynomial_is_the_cut_one` check its two steps;
  `short_interval_is_the_stated_allowance` its allowances and the cut at an
  exact leading term; `short_kernel_is_for_the_small_scales` the threshold;
  `full_cosine_starts_from_the_scale` the leading term of the full kernel on a
  scale that no format brings to it; `short_kernel_is_within_its_bound` the
  derived bound on a denser sample;
  `short_kernel_steps_outward_beside_a_boundary` pins three of the arguments
  found by the comparison of the two kernels. Oracle test
  `trig_short_kernel_boundaries`: fourteen such arguments, both signs, every
  mode, which honour the contract with \\( \eta = 2^{-35} S \\) and would not
  with the bound of the full kernel. Kani harnesses `trig_high3_total`,
  `trig_poly_short_total` and `trig_magnitude_short_total`.
- Unit tests `trig_known_values` (`src/fx.rs`, `src/dec.rs`): values from an
  independent computation with 700 bits, in the six modes; the raw values
  closest to a multiple of \\( \pi / 2 \\), both signs, both ends of the range.
- Oracle tests `trig_*`: random arguments in eight formats of each type, four on
  each side of the threshold, small arguments, arguments beside the multiples of
  \\( \pi / 2 \\); the faithful bound of the format is checked against the
  reference, and the symmetries between the modes.
- Grid test `grid_trig`: every `F` and every `D`, every mode; the six results of
  one argument checked against each other.
- Exhaustive test `trig_small_arguments`: every raw value of a range around
  zero, in small formats.
- Kani harnesses `trig_poly_total`, `trig_reduce_total`, `trig_magnitude_total`,
  `trig_zero` and `trig_small_total`: see
  [Proofs and their limits](../guide/proofs.md).
- The pair and the turns. Unit tests in `src/trig.rs`: `inverse_powers_of_ten`
  recomputes the constants; `binary_turns_reduce_exactly` and
  `decimal_turns_reduce_within_the_bound` check the two reductions against big
  integers; `quarter_turns_are_exact` (every format, every mode, both signs,
  many turns away); `turns_round_once_in_every_mode` (one column per mode);
  `the_pair_is_the_two_calls`. Oracle tests `turns_*`: the contract against the
  reference in turns, the pairs against the separate calls, the period, the
  symmetries and the quarter shift. Grid test `grid_turns`: every `F` and every
  `D`, every mode, beside each twelfth and each sixteenth of a turn. Kani
  harnesses `turns_fx_reduce_total`, `turns_dec_reduce_total`,
  `turns_quarters_exact` and `turns_small_total`.
