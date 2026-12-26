# The 64-bit arctangent

`checked_atan2` and `atan` on `Dec64` and `Fx64` have the contract of
[the 32-bit functions](atan.md): faithful, with a stated bound, and the same
fixed properties. The kernel is a different one: the quotient of two values of
64 bits is taken on 128 bits, and the angle is computed to that precision. This
page states the bound, derives it, gives the measured worst case and the tests
that enforce it.

```rust
use safenum::{Dec64, Rounding};

let d = |s: &str| s.parse::<Dec64<15>>().unwrap();
// The angle of the point (x, y) = (1, 1) is pi / 4 = 0.785398163397448309...
assert_eq!(
    d("1").checked_atan2(d("1"), Rounding::Floor),
    Some(d("0.785398163397448"))
);
assert_eq!(
    d("1").checked_atan2(d("1"), Rounding::Ceil),
    Some(d("0.785398163397449"))
);
// (x, y) = (-1, -1) is at -3 pi / 4 = -2.356194490192344928...
assert_eq!(
    d("-1").checked_atan2(d("-1"), Rounding::Floor),
    Some(d("-2.356194490192345"))
);
// The origin has no angle.
assert_eq!(d("0").checked_atan2(d("0"), Rounding::Floor), None);
// atan(x) is the angle of the point (1, x).
assert_eq!(d("1").atan(Rounding::Floor), d("0.785398163397448"));
```

## The stated bound

`y.checked_atan2(x, mode)` is the angle \\( \theta \\) of the point \\( (x, y)
\\), in \\( (-\pi, \pi] \\). Let \\( t \\) be the true result in steps of the
format (a real number), \\( r \\) the raw value returned and \\( S \\) the
scale. With

\\[ \eta = 2^{-122} S + 2^{-61} < 2^{-59}: \\]

| Mode    | Guarantee                                           |
| ------- | --------------------------------------------------- |
| nearest | \\( \lvert r - t \rvert \le \tfrac{1}{2} + \eta \\) |
| `Floor` | \\( r \le t \\) and \\( t - r < 1 + 2\eta \\)       |
| `Ceil`  | \\( r \ge t \\) and \\( r - t < 1 + 2\eta \\)       |

`Trunc` is `Floor` for a positive angle and `Ceil` for a negative one. The
largest value is that of `Fx64<62>`, \\( 2^{-60} + 2^{-61} \\).

The fixed properties are those of the 32-bit functions:

- **`None`.** For the origin. Otherwise only when the selected value is outside
  the format, which needs a rounded angle of 2 radians or more in `Fx64<62>` (on
  the negative side the last value is \\( -2 \\)). Every other format holds \\(
  \pi \\).
- **`atan`.** `x.atan(mode)` is the angle of the point \\( (1, x) \\). It
  returns a value: \\( \pi / 2 \\) fits in every format. Its magnitude is never
  above that of \\( x \\).
- **Exact points.** The angle of a point of the positive \\( x \\) axis is zero,
  in every mode. No other point has a representable angle, nor one halfway
  between two values ([the proof](atan.md) does not depend on the width).
- **The sign.** The returned value never has the sign opposite to that of \\( y
  \\).
- **Symmetry.** For \\( y \ne 0 \\), the opposite ordinate gives the opposite
  angle computed in the mirrored mode.
- **The quotient only.** \\( (k y, k x) \\) gives the same raw value as \\( (y,
  x) \\) for every integer \\( k \ge 1 \\) that keeps both in range.
- **Beside zero.** In the first octant the upper end of the interval is capped
  at the exact quotient \\( S y / x \\), rounded up: the arctangent of \\( k \\)
  raw steps, for a small \\( k \\), is \\( k \\), or \\( k - 1 \\) in the mode
  that rounds toward zero.

## The method

Let \\( l \le h \\) be the smaller and the larger of \\( \lvert y \rvert \\) and
\\( \lvert x \rvert \\). The angle of the point is, by its octant, \\( \varphi
\\), \\( \pi/2 - \varphi \\), \\( \pi/2 + \varphi \\) or \\( \pi - \varphi \\)
with \\( \varphi = \arctan(l / h) \\) in \\( [0, \pi/4] \\), and takes the sign
of \\( y \\).

1. **The quotient.** \\( t = l / h \\) with 128 fractional bits, rounded down:
   two divisions of 128 bits by 64, through the [reciprocal](wide.md) of \\( h
   \\), which is computed once. For \\( l = h \\) the largest value stands for
   one.
2. **The rotation.** Let \\( i \\) be \\( 64 t \\) rounded to an integer, \\(
   c = i / 64 \\) and \\( d = t - c \\), at most \\( 1/128 \\) in magnitude.
   Then

   \\[ \arctan t = \arctan c + \arctan u, \qquad u = \frac{d}{1 + c t}. \\]

   \\( \arctan c \\) is in a table of 65 values. \\( u \\) is computed without a
   division: with \\( v = d / (1 + c^2) \\), whose factor is in a table of 64
   values, and \\( e = c v \\), at most \\( 2^{-8} \\) in magnitude,

   \\[ u = \frac{v}{1 + e} = v (1 - e)(1 + e^2)(1 + e^4)(1 + e^8) \frac{1}{1 -
   e^{16}}, \\]

   and the last factor is one to \\( 2^{-128} \\).
3. **The series.** \\( \arctan u = u (1 - z P(z)) \\) with \\( z = u^2 \le
   2^{-14} \\) and \\( P(z) = \tfrac{1}{3} - \tfrac{z}{5} + \dots +
   \tfrac{z^7}{17} \\). The first three coefficients are on two limbs; the
   others, whose part is below \\( 2^{-44} \\), on one.
4. **The octant** is applied to \\( \varphi \\) in units of \\( 2^{-126} \\)
   radian, with \\( \pi / 2 \\) to that unit.
5. **Product by the scale, interval and rounding.** The angle times \\( S \\) is
   kept in units of \\( 2^{-62} \\) of a step, and moved by an allowance of \\(
   \lfloor S / 2^{60} \rfloor + 2 \\) units on each side. In the first octant
   the upper end is capped at \\( \lceil S l / h \rceil \\) in the same unit, an
   exact division: \\( \arctan t < t \\). `Floor` rounds the lower end down,
   `Ceil` the upper end up, a nearest mode the best value, after the mode is
   mirrored for a negative \\( y \\).

## The derivation

A unit is \\( 2^{-128} \\). The product of two values of two limbs keeps its
high half and leaves out the product of the low limbs: it is short by less than
3 units.

**The quotient** is short by less than 1 unit, and the arctangent, whose slope
is at most one, by no more.

**The rotation.** \\( i \\), \\( c \\) and \\( d \\) are exact. The factor \\( 1
/ (1 + c^2) \\) is rounded to half a unit and multiplied by \\( d \le 2^{-7}
\\): \\( v \\) is within 3.01 units. \\( e \\) is \\( v i \\) shifted, within
4.01 units; \\( e^2 \\), \\( e^4 \\) and \\( e^8 \\) within 3.1 units each.
These four enter \\( u \\) multiplied by \\( v \le 2^{-7} \\): 0.13 unit
together. The four products that apply them are short by 3 units each, and the
factor left out moves \\( u \\) by less than 0.01 unit. The error of \\( v \\)
is carried with a factor below 1.004. So \\( u \\) is within \\( 3.03 + 0.13 +
12 + 0.01 < 15.2 \\) units.

**The series.** \\( z \\) is within 3 units and at most \\( 2^{-14} \\). The
part on one limb has an error of a few units of \\( 2^{-67} \\), multiplied by
\\( z^3 \le 2^{-42} \\): below one unit, and multiplied again by \\( z \\) in
the next step. Each of the three steps on two limbs has an error below 3.5
units, scaled by \\( z \\) for the next: \\( P \\) is within 3.6 units. The
product \\( z P \\) is within 3.01 units, and \\( u \cdot z P \\) within \\(
2^{-7} \cdot 3.01 + 3 < 3.1 \\) units. The first term left out is \\( u^{19} /
19 < 2^{-137} \\). So \\( \arctan u \\) is within 3.2 units of the arctangent of
the computed \\( u \\), and within \\( 15.2 + 3.2 = 18.4 \\) units of the true
one.

**The first octant.** With half a unit for the tabulated angle and one for the
quotient: within \\( 18.4 + 0.5 + 1 < 21 \\) units of \\( 2^{-128} \\). For \\(
i = 0 \\) only the series and the quotient count.

**The angle.** In units of \\( 2^{-126} \\): \\( 21 / 4 \\), one for the shift,
and at most two for \\( \pi \\), rounded down: within 9 units.

**The result.** The product by the scale is exact on the high limb and truncates
less than one unit on the low one. In units of \\( 2^{-62} \\) of a step, the
best value is within

\\[ 9 \cdot 2^{-126} S \cdot 2^{62} + 1 = \frac{9 S}{2^{64}} + 1 \\]

of the true one, below the allowance \\( \lfloor S / 2^{60} \rfloor + 2 \\) of
the code, which is \\( \eta \\):

\\[ \eta = \left( \frac{S}{2^{60}} + 2 \right) 2^{-62} = 2^{-122} S + 2^{-61}.
\\]

**The interval** is the best value moved by the allowance on each side: the true
magnitude is inside it, and a directed mode never returns a value on the wrong
side. The lower end stops at zero, so the sign is never the opposite one. The
cap of the first octant is above the true value, since \\( \arctan t < t \\) and
the division is rounded up.

**`atan` never above its argument.** For \\( \lvert x \rvert \le 1 \\) the cap
is \\( \lvert x \rvert \\) itself, the quotient by the scale being exact. Above
one, the true result is below the argument by more than \\( (1 - \pi / 4) S \\)
steps, far more than the interval.

## A nearest mode beside a half step

The contract allows a nearest mode to take either neighbour when the true result
is within \\( \eta \\) of the middle between two values, and a directed mode to
step outward within \\( 2 \eta \\) of a representable value.

**One case is known**, and pinned by a unit test: in `Fx64<62>`, the point \\(
(x, y) = (2^{63} - 1, 1) \\) in raw values has the angle \\( \tfrac{1}{2} +
2^{-64} \\) step. The computed best value is exactly the half step, so the tie
rule decides: `NearestTiesEven` returns 0 where the nearest value is 1. The
directed modes are right there. No search over the pairs of a format was made,
and no other case is known.

## The angle in turns

`checked_atan2_turns` and `atan_turns` are those of
[the 32-bit types](atan.md#the-angle-in-turns): the angle divided by \\( 2 \pi
\\), in \\( (-\tfrac{1}{2}, \tfrac{1}{2}] \\), `None` at the origin only.

```rust
use safenum::{Dec64, Rounding};

let d = |s: &str| s.parse::<Dec64<12>>().unwrap();
assert_eq!(d("1").checked_atan2_turns(d("-1"), Rounding::Floor), Some(d("0.375")));
// The point (4, 3) is at 0.102416382349566... turn.
assert_eq!(d("3").checked_atan2_turns(d("4"), Rounding::Floor), Some(d("0.102416382349")));
assert_eq!(d("3").checked_atan2_turns(d("4"), Rounding::Ceil), Some(d("0.102416382350")));
assert_eq!(d("1").atan_turns(Rounding::Ceil), d("0.125"));
```

- **The eight directions.** On an axis or a diagonal the result is the whole
  number of eighths of a turn times the scale, rounded once per `mode` on 128
  bits: correctly rounded, ties included.
- **Elsewhere** the result is irrational. The kernel gives the angle in units of
  \\( 2^{-126} \\) radian, within 9 units. It is multiplied by \\( 1 / (2 \pi)
  \\) on 128 bits, rounded down: the angle in units of \\( 2^{-126} \\) turn is
  within \\( 9 / (2 \pi) + 2 < 4 \\) units. The allowance of the angle in
  radians covers it, so the result is faithful with the \\( \eta \\) above.
- The cap of the first octant, where the angle is below its tangent, is one of
  radians and is not applied.
- **The octant bounds the interval.** A point off the eight directions is
  strictly inside its octant, and the two ends of an octant are whole eighths of
  a turn, which are exact: \( S k / 8 \) and \( S (k + 1) / 8 \). The interval
  is cut at them. Without the cut, a point beside an axis or a diagonal with
  coordinates near \( 2^{63} \) is closer to the end than the allowance, and a
  directed mode in a coarse format could return the step after it: a whole turn
  for the point \( (-2^{63}, 1) \) of `Fx64<1>`, where the answer is half a
  turn. With the cut no result is beyond half a turn, nor beyond the step that
  holds an end of its octant.
- **Cost.** One product of 128 bits by 128 bits more than `checked_atan2`, and
  no division for the cap: the count is about the same.

## Measured worst case

Against a reference computed with 256 fractional bits:

| Quantity                   | Derived bound                | Measured worst case     | Sample                                                                                  |
| -------------------------- | ---------------------------- | ----------------------- | --------------------------------------------------------------------------------------- |
| First octant               | 21 units of \\( 2^{-128} \\) | 7 units                 | quotients beside every \\( i / 64 \\) and every \\( (2i + 1) / 128 \\), and random ones |
| Angle, the octant included | 9 units of \\( 2^{-126} \\)  | 2.9 units               | the same quotients in the four octants                                                  |
| Interval                   | \\( 2 \eta \\) wide          | contains the true value | random pairs in every format, both signs                                                |

## Cost

One reciprocal of 64 bits and four divisions of 128 bits by 64 through it; 14
products of two limbs (three 64-bit by 64-bit products each), five products for
the short part of the series, and two by the scale. There is no loop that
depends on the arguments. The tables are 132 values of two limbs and five of
one: 2168 bytes with \\( \pi / 2 \\).

## Checked by

- Unit tests in `src/atan64.rs`: every constant is recomputed by the reference
  (`tables_are_the_documented_values`); `divisions_are_the_true_quotients` and
  `scaled_adds_or_subtracts_the_product` check the steps;
  `kernel_is_within_its_derived_bound` asserts the two measurements above
  against their bounds; `interval_contains_the_true_value`;
  `rounds_once_in_every_mode` (one column per mode, the four quadrants);
  `nearest_beside_a_half_step` pins the case above;
  `fixed_points_and_the_origin`, `beside_zero_the_results_are_correctly_rounded`
  and `the_quotient_only` cover the fixed properties.
- Unit tests `atan_known_values` (`src/fx64.rs`, `src/dec64.rs`): values from an
  independent computation, in the six modes, with the limit of `Fx64<62>`.
- Oracle tests `atan64_*`: random points in seven formats of each type, points
  beside the axes and the diagonals; the faithful bound against the reference,
  the symmetries, and `atan` against `checked_atan2`. `trig64_narrow_*`: a point
  of 32 bits gives the result of the 32-bit function or its neighbour.
- Grid test `grid_atan64`: every `F` and every `D`, every mode.
- Exhaustive test `atan2_64_small_arguments`: every pair of a range around the
  origin, in small formats and in the finest.
- Kani harnesses `atan64_fixed_cases`, `atan64_first_octant_total` and
  `atan64_interval_small`: see [Proofs and their limits](../guide/proofs.md).
- In turns. Unit tests in `src/atan64.rs`: `inverse_of_a_turn`,
  `turns_of_the_origin`, `turns_on_the_eight_directions_round_once` (one column
  per mode, ties included) and `turns_round_once_in_every_mode`. Oracle tests
  `atan_turns64_*`: the contract against the reference divided by \\( 2 \pi \\),
  the eight directions, the symmetry and the common factor. Grid test
  `grid_atan_turns64`: every `F` and every `D`, every mode. Kani harnesses
  `atan64_turns_fixed_cases` and `atan64_turns_interval_small`.
