# The arctangent

`checked_atan2` gives the angle of a point from its two coordinates, and `atan`
the arctangent of one value, both in radians and on both types. They are
faithful functions of the [precision contract](functions.md), and this page
follows its four parts: the stated bound, its derivation, the measured worst
case, and the tests that enforce it.

```rust
use safenum::{Dec32, Rounding};

let d = |s: &str| s.parse::<Dec32<4>>().unwrap();
// The angle of the point (x, y) = (1, 1) is pi / 4 = 0.78539816...
assert_eq!(d("1").checked_atan2(d("1"), Rounding::Floor), Some(d("0.7853")));
assert_eq!(d("1").checked_atan2(d("1"), Rounding::Ceil), Some(d("0.7854")));
// The ordinate comes first, as in atan2(y, x). Below the x axis the angle
// is negative: (x, y) = (-1, -1) is at -3 pi / 4 = -2.35619449...
assert_eq!(d("-1").checked_atan2(d("-1"), Rounding::Floor), Some(d("-2.3562")));
// The origin has no angle.
assert_eq!(d("0").checked_atan2(d("0"), Rounding::Floor), None);
// atan(x) is the angle of the point (1, x).
assert_eq!(d("1").atan(Rounding::Floor), d("0.7853"));
```

## The stated bound

`y.checked_atan2(x, mode)` is the angle \\( \theta \\) of the point \\( (x, y)
\\), in \\( (-\pi, \pi] \\): the angle whose tangent is \\( y / x \\), in the
quadrant of the point. It has the sign of \\( y \\); on the negative \\( x \\)
axis it is \\( \pi \\).

Let \\( t \\) be the true result in steps of the format (a real number), and \\(
r \\) the raw value returned. With \\( \eta = 2^{-25} \\):

| Mode    | Guarantee                                           |
| ------- | --------------------------------------------------- |
| nearest | \\( \lvert r - t \rvert \le \tfrac{1}{2} + \eta \\) |
| `Floor` | \\( r \le t \\) and \\( t - r < 1 + 2\eta \\)       |
| `Ceil`  | \\( r \ge t \\) and \\( r - t < 1 + 2\eta \\)       |

`Trunc` is `Floor` for a positive angle and `Ceil` for a negative one. The bound
derived below is much smaller, \\( \eta \le 2^{-64.8} S + 2^{-52.9} \\) with \\(
S \\) the scale, at most \\( 2^{-34} \\); the stated value is the one common to
the faithful functions.

**`None`.** For the origin, \\( x = y = 0 \\). Otherwise only when the value
selected by these rules is outside the format, which needs a rounded angle of 2
radians or more in `Fx32<30>`, or above 2.147 483 647 in `Dec32<9>` (on the
negative side, the last values are \\( -2 \\) and \\( -2.147 483 648 \\)). The
test is on the rounded value: under `Ceil` an angle above \\( 2 - 2^{-30} \\)
already rounds to 2. Every other format holds \\( \pi \\).

**`atan`.** `x.atan(mode)` is the angle of the point \\( (1, x) \\), in \\(
(-\pi/2, \pi/2) \\). It returns a value, not an `Option`: \\( \pi / 2 \\) fits
in every format. Its magnitude is never above that of \\( x \\).

**Exact points.** The angle of a point of the positive \\( x \\) axis is zero,
in every mode; so \\( \arctan 0 = 0 \\). No other point has a representable
angle, nor one halfway between two values. If \\( \theta \ne 0 \\) were
rational, \\( e^{2 i \theta} \\) would be transcendental, by the theorem of
Lindemann and Weierstrass; but it equals \\( (x + i y)^2 / (x^2 + y^2) \\), a
quotient of integers and \\( i \\).

**The sign.** The returned value never has the sign opposite to that of \\( y
\\).

**Symmetry.** For \\( y \ne 0 \\), the opposite ordinate gives the opposite
angle computed in the mirrored mode: `Floor` for `Ceil` and `Ceil` for `Floor`;
`Trunc` and the nearest modes give the opposite value.

**The quotient only.** The result depends on \\( y / x \\) and the quadrant, not
on the size of the coordinates: \\( (k y, k x) \\) gives the same raw value as
\\( (y, x) \\) for every integer \\( k \ge 1 \\) that keeps both in range.

**Beside zero.** For a point within \\( 1/128 \\) of the positive \\( x \\)
axis, the result starts from the exact quotient \\( S y / x \\). The arctangent
of \\( k \\) raw steps, for a small \\( k \\), is \\( k \\) steps less a
correction far below one step: it returns \\( k \\), or \\( k - 1 \\) in the
mode that rounds toward zero.

## The method

Let \\( a \\) and \\( b \\) be the magnitudes of the raw values of \\( y \\) and
\\( x \\), \\( h \\) the larger of the two and \\( l \\) the smaller.

1. **Octant.** \\( \varphi = \arctan(l / h) \\) is in \\( [0, \pi / 4] \\). The
   magnitude of the angle is \\( \varphi \\), \\( \pi / 2 - \varphi \\), \\( \pi
   / 2 + \varphi \\) or \\( \pi - \varphi \\), by the sign of \\( x \\) and by
   which of \\( a \\) and \\( b \\) is the larger. The scale plays no part in
   \\( l / h \\): the two values have the same format.
2. **Rotation.** With \\( i \\) the integer nearest to \\( 64 l / h \\) (the
   quotient \\( \lfloor 128 l / h \rfloor \\) is at most 128: eight steps of
   comparison and subtraction give it, one bit a step),

   \\[ \varphi = \arctan \frac{i}{64} + \arctan u, \qquad u = \frac{64 l - i
   h}{64 h + i l}, \qquad \lvert u \rvert \le \frac{1}{128}. \\]

   This is the formula of the tangent of a difference; \\( u \\) is an exact
   quotient of two integers. The 64 non-zero angles \\( \arctan(i / 64) \\) are
   tabulated on 64 bits.
3. **Leading term.** \\( W = S \lvert u \rvert \\) steps is computed with 52
   fractional bits by one division: the numerator, shifted left by 52 bits, is
   below \\( 2^{112} \\), and it is divided by the reciprocal of the
   denominator, which is computed without a division ([Division](division.md)).
   The quotient is the floor, exactly, and the remainder tells whether it is
   exact.
4. **Correction.** \\( \arctan u = u (1 - z P(z)) \\) with \\( z = u^2 \le
   2^{-14} \\) and \\( P(z) = 1/3 - z/5 + z^2/7 - z^3/9 \\). The value of \\( u
   \\) for the correction is taken from \\( W \\) by the inverse of the scale (a
   shift in binary, a 128-bit product in decimal).
5. **Interval and rounding.** Each part is kept as a lower and an upper bound,
   in units of \\( 2^{-62} \\) of a step, and the bounds are added or subtracted
   through the two steps above. `Floor` rounds the lower end down, `Ceil` rounds
   the upper end up and a nearest mode rounds the middle, after the mode is
   mirrored for a negative angle. The result is `None` if it is outside the
   format.

## The derivation

A unit is \\( 2^{-62} \\) of a step.

**The rotation.** Since \\( i \\) is the nearest integer, \\( \lvert 64 l - i h
\rvert \le h / 2 \le 2^{30} \\), and the denominator is at least \\( 64 h \\):
so \\( \lvert u \rvert \le 1 / 128 \\). The product \\( S \lvert 64 l - i h
\rvert \\) is at most \\( 2^{60} \\) and the denominator at most \\( 2^{38} \\):
a remainder shifted by 26 bits stays below \\( 2^{64} \\).

**The leading term** is below the true quotient by less than \\( 2^{-52} \\)
step, that is \\( 2^{10} \\) units, and equal to it when the last remainder is
zero. The upper bound adds \\( 2^{10} \\) units only in the first case.

**The correction.** Its errors, for \\( \delta = W z P(z) \\):

- \\( u \\) is taken from \\( W \\), short by at most \\( 2^{-52} / S \\), and
  truncated to \\( 2^{-64} \\) twice. In \\( \delta \\), whose derivative in \\(
  u \\) is \\( 2 S u^2 / 3 \\) steps, this is at most \\( 0.05 \\) unit and \\(
  S u^2 / 3 \\) units. The truncated \\( W \\) is also the factor of the
  product: \\( 0.02 \\) unit more.
- The first term left out of the series is \\( u z^5 / 11 \\), below \\( 2^{-73}
  u \\): \\( 2^{-11} S u \\) units.
- \\( z \\) keeps the high half of the square, short by less than \\( 2^{-64}
  \\): with \\( P \le 1/3 \\), that is \\( S u / 12 \\) units.
- The coefficients are rounded to \\( 2^{-64} \\) and Horner's rule truncates
  its products, which are scaled by \\( z \\); the product \\( z P \\) keeps its
  high half. Together less than \\( 1.01 \cdot 2^{-64} \\) on \\( z P \\): \\(
  0.2525 S u \\) units.
- The product by \\( W \\) truncates less than one unit.

In all \\( (2^{-11} + 1/12 + 0.2525) S u \\), less than \\( 0.34 S u + 1.4 \\)
units. The code takes \\( q + 2 \\) units, with \\( q \\) the integer part of
\\( S u \\) in steps: since \\( S u < q + 1 \\), the error is below \\( 0.34 q +
1.74 \\).

**The table.** An entry is rounded to \\( 2^{-64} \\): half a unit of the table
is \\( S / 8 \\) units. The product by the scale is exact and its shift
truncates less than one unit. The code takes \\( \lfloor S / 8 \rfloor + 2 \\)
units on each side. For \\( i = 0 \\) the entry is zero and nothing is added:
\\( \varphi \\) is the interval of step 4 alone.

**The quarter turn.** \\( \pi / 2 \\) is stored on 128 bits, rounded down, and
its product by the scale is truncated: \\( S \pi / 2 \\) is above the computed
value by less than two units, and \\( S \pi \\) by less than four.

**The result.** On each side of the middle of the interval:

\\[ \frac{S}{8} + 2 + \frac{S}{128} + 2 + 2^{9} + 2 \le \frac{S}{8} +
\frac{S}{128} + 520 \text{ units}, \\]

so

\\[ \eta \le \left( \frac{S}{8} + \frac{S}{128} + 520 \right) 2^{-62} <
2^{-64.8} S + 2^{-52.9} \text{ steps}, \\]

which is \\( 2^{-34.9} \\) step in `Fx32<30>` and less elsewhere.

The interval is twice as wide, within \\( 2\eta \\). Since the true magnitude is
inside the interval, a directed mode never returns a value on the wrong side.

**The sign and the range.** The kernel works on magnitudes, and the sign of \\(
y \\) is applied last: the result cannot have the opposite sign. For `atan`, the
angle is below \\( \pi / 2 \\), at most \\( 1.69 \cdot 10^9 \\) steps, which
fits. Its magnitude is at most that of the raw argument \\( a \\): for \\(
\lvert a \rvert < S / 128 \\) the upper end of the interval is at most the exact
quotient, \\( \lvert a \rvert \\) steps. Beyond, \\( x - \arctan x \\) increases
with \\( x \\) and is more than \\( x^3 / 8 \\) up to one: \\( \arctan x \\) is
below \\( x \\) by \\( 2^{-17} \\) step at least in every format, far more than
the width of the interval.

## Directed modes near a representable value

The contract allows a directed mode to return the next value outward when the
true result lies within \\( 2\eta \\) of a representable value. A nearest mode
has the same freedom within \\( \eta \\) of the middle between two values, where
either neighbour is within \\( \tfrac{1}{2} + \eta \\).

**Rare by chance, found by search.** The interval is at most \\( 2^{-33.8} \\)
step wide, in `Fx32<30>`: about one random point in \\( 2^{34} \\) falls inside
it, and a scan of the arctangent of every positive value of `Fx32<30>` found
none. A directed search finds them in every format: it takes the continued
fraction of the tangent of a whole or half number of steps, whose convergents
are the pairs \\( (y, x) \\) closest to that direction. Three of them are pinned
by the unit test `atan2_modes_beside_a_boundary`.

| Format     | \\( (y, x) \\) raw           | True result, in steps         | Returned                               |
| ---------- | ---------------------------- | ----------------------------- | -------------------------------------- |
| `Fx32<30>` | (1 728 466 178, 521 099 581) | 1 372 222 123.000 000 000 058 | `Floor` 1 372 222 122, one step below  |
| `Fx32<30>` | (633 113 839, 2 104 989 872) | 313 705 849.499 999 999 972   | nearest 313 705 850, the further value |
| `Fx32<16>` | (196 608, 2 147 483 642)     | 5.999 999 999 999 999 990 6   | `Ceil` 7, one step above               |

The excess over the correctly rounded result is \\( 2^{-34.0} \\) step in the
first row and \\( 2^{-35.1} \\) in the second, inside the bound.

**Not beside zero.** Near the positive \\( x \\) axis the leading term is an
exact quotient and the table adds nothing. When that quotient is a whole number
of steps, the true result is just below it: `Ceil` returns it, and `Floor` one
step less, as it must.

## The angle in turns

`y.checked_atan2_turns(x, mode)` is the same angle counted in turns, \\( \theta
/ (2 \pi) \\), in \\( (-\tfrac{1}{2}, \tfrac{1}{2}] \\); `atan_turns` is the
angle of the point \\( (1, x) \\), in \\( (-\tfrac{1}{4}, \tfrac{1}{4}) \\). The
result feeds `sin_turns` and `cos_turns`, or a phase counter, without a constant
derived from \\( \pi \\).

```rust
use safenum::{Dec32, Rounding};

let d = |s: &str| s.parse::<Dec32<4>>().unwrap();
// The eight directions are exact.
assert_eq!(d("1").checked_atan2_turns(d("1"), Rounding::Floor), Some(d("0.125")));
assert_eq!(d("0").checked_atan2_turns(d("-2"), Rounding::Ceil), Some(d("0.5")));
assert_eq!(d("-3").checked_atan2_turns(d("0"), Rounding::Ceil), Some(d("-0.25")));
// The point (4, 3) is at 0.10241638... turn.
assert_eq!(d("3").checked_atan2_turns(d("4"), Rounding::Floor), Some(d("0.1024")));
assert_eq!(d("3").checked_atan2_turns(d("4"), Rounding::Ceil), Some(d("0.1025")));
assert_eq!(d("0").checked_atan2_turns(d("0"), Rounding::Floor), None);
```

**The range.** The result is at most half the scale in magnitude, which every
format holds once rounded: `None` is returned for the origin only.

**The eight directions.** On an axis or a diagonal the angle is a whole number
\\( k \\) of eighths of a turn, \\( -3 \le k \le 4 \\), and the result is \\( k
S / 8 \\) rounded once per `mode`: it is correctly rounded, ties included, and
exact wherever the format holds it (three fraction bits, three decimals). The
rounding is that of a signed value: `Floor` goes down for a negative angle.

**Everywhere else the result is irrational.** If \\( \theta / (2 \pi) \\) is
rational and \\( \tan \theta \\) is rational, then \\( \tan \theta \\) is 0 or
\\( \pm 1 \\) (the tangent of a rational number of turns is an algebraic integer
divided by a power of two only in these cases; this is the companion of Niven's
theorem for the tangent). The quotient of two raw values is rational, so off the
eight directions no result is representable nor halfway between two values, and
the interval method applies.

**The method and the bound.** The kernel gives the interval of \\( S \theta \\)
in radians as above. The end that the mode reads (the lower one, the upper one,
or their middle for a nearest mode) is multiplied by \\( 1 / (2 \pi) \\), stored
on 128 bits and rounded down; an upper end is then raised by two units, for the
constant and the two truncations. The interval of the angle in turns is \\( 2
\pi \\) times narrower than that in radians, plus those two units: the derived
bound of the angle in radians holds, and so does the stated one. The sign is
that of the ordinate, and the directed modes are mirrored for a negative angle.

**Cost.** One product of 128 bits by 128 bits, four 64-bit products: the count
of `checked_atan2` on average, since the eight directions return early, and 140
instructions more at most, on the target and the inputs of
[the cost table](../guide/cost.md). The constant is 16 bytes.

## Measured worst case

Against a reference computed with 256 fractional bits, on the sample of the unit
test (another sample can give a slightly different worst case, within the
derived bound):

| Quantity                                  | Derived bound                       | Measured worst case |
| ----------------------------------------- | ----------------------------------- | ------------------- |
| Middle of the interval, scales below 2^20 | \\( S / 8 + S / 128 + 520 \\) units | 98.5 % of the bound |
| Middle of the interval, scales from 2^20  | the same                            | 93.5 % of the bound |

The sample, in every format: the axes, the diagonals, the ends of the range, the
ends of the 64 table intervals with the largest coordinates, and 180 random
points.

In the coarse formats the bound is the last bit of the quotient, \\( 2^{-52} \\)
step, and the middle of the interval is half of it away when the quotient ends
just there. In the fine formats it is the rounding of the table, and one entry
is rounded by almost half a unit.

## Cost

Eight steps of comparison for the index, one reciprocal and one division by it
for the quotient (no division instruction and no software division), three
128-bit products (the inverse of the scale, the correction, the quarter turn), a
square, four products in the polynomial (a fixed loop over its four
coefficients), one by the polynomial, one for the table, and shifts. No loop
depends on the arguments. The constants are the table of 65 angles, 4
coefficients and \\( \pi / 2 \\): 568 bytes; the inverses of the powers of ten
are shared with the powers.

Monotonicity is not claimed for these functions.

## Checked by

- Unit tests in `src/atan.rs`: every constant is recomputed by the reference
  (`tables_are_the_documented_values`); `small_starts_from_the_exact_quotient`
  checks the leading term and its correction;
  `small_is_the_one_of_the_long_division` compares it with the long division it
  replaces, and `quotient7_is_the_quotient` the index with its division;
  `kernel_contains_the_true_value` asserts that the interval contains the true
  value, its width, and the measurements above; `fixed_cases`,
  `rounds_once_in_every_mode` (one column per mode, every octant),
  `beside_zero_the_results_are_correctly_rounded` and
  `the_range_ends_at_the_last_value` cover the fixed properties.
- Unit tests `atan2_known_values` (`src/fx.rs`, `src/dec.rs`): values from an
  independent computation with 700 bits, in the six modes; the axes, the
  diagonals, the ends of the range, points beside the ends of the table
  intervals.
- Oracle tests `atan_*`: random points in six formats of each type, small
  coordinates, multiples of a common factor; the faithful bound is checked
  against the reference, with the symmetry, the common factor and `atan` against
  `checked_atan2`.
- Grid test `grid_atan`: every `F` and every `D`, every mode; the six results of
  one point checked against each other.
- Exhaustive test `atan2_small_arguments`: every pair of coordinates up to 48 in
  magnitude, in eight formats.
- Kani harnesses `atan2_fixed_cases` and `atan_angle_small`: see
  [Proofs and their limits](../guide/proofs.md).
- In turns. Unit tests in `src/atan.rs`: `inverse_of_a_turn` recomputes the
  constant; `eighths_of_the_eight_directions`; `turns_of_the_origin`;
  `turns_on_the_eight_directions_round_once` (one column per mode, ties
  included, both signs) and `turns_round_once_in_every_mode` (the four
  quadrants). Oracle tests `atan_turns_*`: the contract against the reference
  divided by \\( 2 \pi \\), the eight directions at every magnitude,
  `atan_turns` against `checked_atan2_turns`, the symmetry and the common
  factor. Grid test `grid_atan_turns`: every `F` and every `D`, every mode. Kani
  harnesses `atan_turns_eighths_total`, `atan_turns_fixed_cases` and
  `atan_turns_small`.
