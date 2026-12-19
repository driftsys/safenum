# The 64-bit sine and cosine

`sin` and `cos` on `Dec64` and `Fx64` take an angle in radians and have the
contract of [the 32-bit functions](trig.md): faithful, with a stated bound, and
the same fixed properties. The kernel is a different one: a result of 64 bits
needs more than the 64 significant bits the 32-bit kernel computes. This page
states the bound, derives it, gives the measured worst case and the tests that
enforce it.

```rust
use safenum::{Dec64, Rounding};

let x: Dec64<15> = "1".parse().unwrap();
// sin(1) = 0.841470984807896506... and cos(1) = 0.540302305868139717...
assert_eq!(x.sin(Rounding::Floor).to_string(), "0.841470984807896");
assert_eq!(x.sin(Rounding::Ceil).to_string(), "0.841470984807897");
assert_eq!(x.cos(Rounding::NearestTiesEven).to_string(), "0.540302305868140");
// The sine is odd and the cosine even, in every mode.
let m = x.checked_neg().unwrap();
assert_eq!(m.sin(Rounding::Floor).to_string(), "-0.841470984807897");
assert_eq!(m.cos(Rounding::Floor), x.cos(Rounding::Floor));
```

Both functions return a value, not an `Option`: the result is within one in
magnitude, and one is a value of every format.

## The stated bound

Let \\( y \\) be the true result in steps of the format (the true raw value, a
real number), \\( r \\) the raw value returned and \\( S \\) the scale. With

\\[ \eta = 2^{-108} S + 2^{-61} \le 2^{-45}: \\]

| Mode    | Guarantee                                           |
| ------- | --------------------------------------------------- |
| nearest | \\( \lvert r - y \rvert \le \tfrac{1}{2} + \eta \\) |
| `Floor` | \\( r \le y \\) and \\( y - r < 1 + 2\eta \\)       |
| `Ceil`  | \\( r \ge y \\) and \\( r - y < 1 + 2\eta \\)       |

`Trunc` is `Floor` for a positive true result and `Ceil` for a negative one. The
largest value is that of `Fx64<62>`, \\( 2^{-46} + 2^{-61} \\); in `Dec64<18>`
it is \\( 2^{-48.2} \\), and \\( 2^{-61} \\) from `Fx64<46>` down.

The fixed properties are those of the 32-bit functions, in every format:

- **Exact points.** \\( \sin 0 = 0 \\) and \\( \cos 0 = 1 \\) in every mode. No
  other argument has a representable result, nor one halfway between two values.
- **The range.** \\( \lvert r \rvert \le S \\), and for the sine \\( \lvert r
  \rvert \le \lvert a \rvert \\) with \\( a \\) the raw argument.
- **The sign.** The returned value never has the sign opposite to the true one,
  however close the argument is to a multiple of \\( \pi / 2 \\).
- **Symmetry.** \\( \cos(-x) = \cos x \\) in every mode. \\( \sin(-x) \\) is the
  opposite of \\( \sin x \\) computed in the mirrored mode.
- **Beside zero.** For one raw step, and as long as the true result is within
  one step of its leading term, \\( \sin \\) returns the argument itself, or one
  step less in magnitude in the mode that rounds toward zero, and \\( \cos \\)
  returns one, or one step less under `Floor` and `Trunc`.

## The method

Let \\( a \\) be the raw argument, so \\( x = a / S \\). As on 32 bits the
argument is counted in quarter turns:

\\[ \lvert x \rvert \cdot \frac{2}{\pi} = q + g, \qquad q \text{ an integer},
\quad \lvert g \rvert \le \tfrac{1}{2}, \\]

and the result is, by \\( q \\) modulo 4 (one more for the cosine), \\( \sin
\theta \\), \\( \cos \theta \\), \\( -\sin \theta \\) or \\( -\cos \theta \\)
with \\( \theta = \pi g / 2 \\).

1. **Reduction.** The constant \\( 2 / (\pi S) \\) is stored on 192 bits,
   rounded down: in binary one constant of 256 bits, shifted by the number of
   fractional bits; in decimal nineteen constants. Its product with \\( \lvert a
   \rvert \\) has four limbs. The highest is \\( q \\), the next two are \\( g
   \\) with 128 fractional bits, and the lowest is dropped. There is no
   division.
2. **Kernel.** With \\( z = g^2 \le 1/4 \\):

   \\[ \cos \theta = \sum_{k=0}^{14} (-1)^k c_k z^k, \quad c_k = \frac{(\pi /
   2)^{2k}}{(2k)!}; \qquad \sin \theta = g \sum_{k=0}^{13} (-1)^k p_k z^k, \quad
   p_k = \frac{(\pi / 2)^{2k+1}}{(2k+1)!}. \\]

   Both sums are evaluated by Horner's rule. The first eight coefficients are on
   two limbs, in units of \\( 2^{-126} \\). The others are small, \\( c_8 <
   2^{-33} \\) and \\( p_8 < 2^{-37} \\): their part of the sum, the _tail_, is
   computed on one limb, in units of \\( 2^{-96} \\) for the cosine and \\(
   2^{-100} \\) for the sine, and enters the sum at the power \\( z^8 \\).
3. **Product by the scale.** The kernel gives the magnitude relative to one, \\(
   m \\), in units of \\( 2^{-126} \\). The result is \\( S m \\), kept in units
   of \\( 2^{-62} \\) of a step.
4. **Interval and rounding.** The best value is moved by an allowance of \\(
   \lfloor S / 2^{46} \rfloor + 2 \\) units on each side. The upper end is
   capped at one, \\( S \\) steps; for the sine of an angle below a quarter turn
   (\\( q = 0 \\)) it is capped at the argument, \\( \lvert a \rvert \\) steps,
   since \\( \sin x < x \\). `Floor` rounds the lower end down, `Ceil` rounds
   the upper end up and a nearest mode rounds the best value, after the mode is
   mirrored for a negative result.

The 32-bit kernel normalises \\( g \\), so that a small rest keeps 64
significant bits. This one does not: it carries absolute errors relative to one,
which is what a bound in steps of the result needs, and its 128 bits leave room
for it.

## The derivation

A unit is \\( 2^{-126} \\), relative to one.

**The reduction.** The stored constant is below the true one by less than \\(
2^{-192} \\) of its unit and \\( \lvert a \rvert \le 2^{63} \\): the count of
quarter turns is below the true one by less than \\( 2^{-129} \\). The dropped
limb takes less than \\( 2^{-128} \\) more. So \\( g \\) is within \\( 1.5 \cdot
2^{-128} \\), that is 0.375 unit, of the true rest, and the result moves by less
than \\( \tfrac{\pi}{2} \cdot 0.375 < 0.6 \\) unit.

**The sign.** The reduction could give the wrong sign to \\( g \\) only if the
argument were within \\( 2^{-127} \\) quarter turn of a multiple of \\( \pi / 2
\\). The closest approach of a raw value to a non-zero multiple of \\( \pi / 2
\\), over the 82 formats, is \\( \lvert g \rvert = 2^{-67.87} \\): the raw value
2 539 651 352 978 210 059 of `Fx64<52>` is \\( 359 \pi / 2 \\) to that distance
(and its double in `Fx64<53>`). The closest raw value of each format is found
with the continued fraction of \\( 2 / (\pi S) \\), whose convergents are the
best approximations, and is listed in the unit tests. So the sign of \\( g \\),
and with it the sign of the result, is always the true one.

**The square.** The product of two values of two limbs keeps its high half and
leaves out the product of the low limbs: it is short by less than 3 units of its
result. \\( z \\) is in units of \\( 2^{-128} \\): short by less than 0.75 unit.

**The tail.** Its coefficients are rounded to its own unit and each Horner step
truncates one product; the steps are scaled by \\( z \le 1/4 \\), so the sum of
these errors is below \\( (1 + \tfrac{1}{2})(1 + \tfrac{1}{4} + \tfrac{1}{16} +
\dots) = 2 \\) units of the tail. The tail is multiplied by \\( z^8 \le 2^{-16}
\\): this is \\( 2 \cdot 2^{-96} \cdot 2^{-16} = 2^{15} \\) units for the
cosine, and \\( 2 \cdot 2^{-100} \cdot 2^{-16} = 2^{11} \\) units for the series
of the sine. The first term left out is \\( c_{15} z^{15} < 2^{-118.2} \\), 226
units, for the cosine, and \\( p_{14} z^{14} < 2^{-111.9} \\), 17 600 units, for
the series of the sine. \\( z \\) is read on its high limb there: an error below
\\( 2^{-64} \\), times \\( c_9 z^8 < 2^{-57} \\), far below one unit.

**The first eight terms.** Each coefficient is rounded to half a unit and each
step is short by less than 3 units; scaled by \\( z \le 1/4 \\), this is below
\\( 3.5 \cdot \tfrac{4}{3} < 4.7 \\) units. The error of \\( z \\) moves the sum
by less than \\( c_1 \cdot 0.75 < 0.93 \\) unit. No step underflows: the
coefficients decrease, so a partial sum is at most its first coefficient and the
product subtracted from the previous one is smaller.

**The kernel.** For the cosine: \\( 2^{15} + 226 + 4.7 + 0.93 + 0.6 < 33\,002
\\) units. For the sine the series is multiplied by \\( g \le 1/2 \\), a product
short by less than 3 units: \\( \tfrac{1}{2}(2^{11} + 17\,600 + 4.7 + 0.5) + 3 +
0.6 < 9\,831 \\) units. Both are below \\( 2^{15.01} \\) units: the kernel is
within \\( 2^{-110.9} \\) of the true value, relative to one.

**The result.** The product by the scale is exact on its high limb and truncates
less than one unit of the result on its low limb. In units of \\( 2^{-62} \\) of
a step, the best value is therefore within

\\[ 2^{-110.9} S \cdot 2^{62} + 1 < \frac{S}{2^{48.9}} + 1 \\]

of the true one, below the allowance \\( \lfloor S / 2^{46} \rfloor + 2 \\) of
the code. That allowance is \\( \eta \\):

\\[ \eta = \left( \frac{S}{2^{46}} + 2 \right) 2^{-62} = 2^{-108} S + 2^{-61}.
\\]

**The interval** is the best value moved by the allowance on each side, so its
width is \\( 2 \eta \\), and the true magnitude is inside it: a directed mode
never returns a value on the wrong side. The lower end stops at zero.

**The range.** The upper end is capped at the scale, so no mode returns more
than one. The series of the cosine is at most its first coefficient, one, so the
best value is at most the scale too. For the sine with \\( q = 0 \\) the cap is
the argument; the best value is above it by less than the allowance, at most \\(
2^{16} + 2 \\) units, far below half a step, and rounds to the argument at most.
With \\( q \ge 1 \\) the argument is above \\( \pi / 4 \\) and its sine is below
it by more than \\( 0.07 S \\) steps, far more than the width of the interval.

## Directed modes near a representable value

The contract allows a directed mode to return the next value outward when the
true result lies within \\( 2\eta \\) of a representable value, and a nearest
mode to take either neighbour within \\( \eta \\) of the middle between two
values.

**No case is known.** The interval is at most \\( 2^{-45} \\) step wide, in
`Fx64<62>`: about one argument in \\( 2^{45} \\) falls inside it, and no search
over the \\( 2^{63} \\) arguments of a format was made. The cases that the
[32-bit page](trig.md) lists for `Fx32<30>` are not cases here: on the same
arguments `Fx64<30>` returns the best value in every mode (unit test
`finer_than_the_32_bit_kernel`).

**Not beside the fixed values.** Beside zero the sine is capped at its argument
and the correction is far below a step: the results are correctly rounded.
Beside a multiple of \\( \pi / 2 \\), the result that is close to one stays
strictly below one, so `Ceil` returns one and `Floor` one step less; the result
that is close to zero is known to \\( \eta \\) and has the sign of the true one.

## The pair, and angles in turns

`sin_cos`, `sin_turns`, `cos_turns` and `sin_cos_turns` are those of
[the 32-bit types](trig.md#angles-in-turns), with this kernel.

```rust
use safenum::{Dec64, Rounding};

let d = |s: &str| s.parse::<Dec64<12>>().unwrap();
let x = d("0.125");
// An eighth of a turn: 0.707106781186547...
assert_eq!(x.sin_turns(Rounding::Floor), d("0.707106781186"));
assert_eq!(x.sin_cos_turns(Rounding::Ceil), (d("0.707106781187"), d("0.707106781187")));
assert_eq!(d("0.75").sin_cos_turns(Rounding::Floor), (d("-1"), d("0")));
let one = d("1");
assert_eq!(one.sin_cos(Rounding::Floor), (one.sin(Rounding::Floor), one.cos(Rounding::Floor)));
```

- **The pair.** One reduction, and the kernel on the same \\( q \\) and \\( g
  \\) for each value: the results of `sin` and `cos`, bit for bit.
- **The reduction in turns.** In binary it is exact: \\( q \\), kept modulo \\(
  2^{64} \\), and \\( g \\) are bits of \\( 4 \lvert a \rvert \\). In decimal
  the whole turns are removed by an exact remainder and the quarters by two
  comparisons; the rest is zero exactly when the angle is a whole number of
  quarter turns, and otherwise the product by \\( \lfloor 2^{192} / S \rfloor
  \\), below the true one by less than \\( 2^{-127} \\): no more than the
  reduction of an angle in radians. Its sign is the true one, since the true
  rest is zero, one half, or more than \\( 2^{-61} \\) away from both.
- **Exact points.** A whole number of quarter turns gives 0, 1 or -1 in every
  mode, without the kernel. No other angle has a representable result, nor one
  halfway between two values, by Niven's theorem.
- **The bound.** Elsewhere the result is faithful with the \\( \eta \\) above.
  The range, the sign and the symmetries hold; the cap of the sine at its
  argument is one of radians and does not apply. The period and the quarter
  shift are exact, as on 32 bits.
- **Cost.** Two shifts in binary; in decimal a division of 64 bits by the scale
  and three products. The constants are 19 more inverses of three limbs: 456
  bytes.

## Measured worst case

Against a reference computed with 256 fractional bits, on the sample of the unit
test:

| Quantity                   | Derived bound         | Measured worst case            | Sample                                                                                                      |
| -------------------------- | --------------------- | ------------------------------ | ----------------------------------------------------------------------------------------------------------- |
| Kernel, reduction included | \\( 33\,002 \\) units | \\( 19\,599 \\) units          | every format: the raw values closest to a multiple of \\( \pi / 2 \\), fixed fractions of a turn, 80 random |
| Width of the interval      | \\( 2 \eta \\)        | within, around the true result | the same sample                                                                                             |

A unit is \\( 2^{-126} \\) relative to one: the measured worst case is \\(
2^{-111.7} \\), or \\( 2^{-49.7} \\) of a step in the finest format.

## Cost

Three 64-bit by 64-bit products for the reduction; in the kernel, one square and
eight Horner steps on two limbs (three products each), six or seven steps on one
limb, and one more two-limb product for the sine; two products by the scale: 39
products for the cosine and 41 for the sine. Each is four 32-bit by 32-bit
multiplications. There is no division and no loop that depends on the argument.
The constants are 61 limbs for the inverses of \\( \pi \\) and 45 for the
coefficients: 848 bytes.

Monotonicity is not claimed for these functions.

## Checked by

- Unit tests in `src/trig64.rs`: every constant is recomputed by the reference
  (`tables_are_the_documented_values`); `reduction_splits_the_product` and
  `series_alternates` check the two steps;
  `closest_approach_is_the_documented_one` checks the distance stated above on
  the raw values of the list; `kernel_contains_the_true_value` asserts that the
  interval contains the true value, that it is no wider than the allowance, and
  the measurement above against its bound; `zero_is_exact`,
  `rounds_once_in_every_mode` (one column per mode, both signs, both ends of the
  range), `beside_zero_the_results_are_correctly_rounded`,
  `beside_a_quarter_turn_the_sine_stays_below_one`, `never_above_one` and
  `finer_than_the_32_bit_kernel` cover the fixed properties.
- Unit tests `trig_known_values` (`src/fx64.rs`, `src/dec64.rs`): values from an
  independent computation with 760 bits, in the six modes; the raw values
  closest to a multiple of \\( \pi / 2 \\), both signs, both ends of the range.
- Oracle tests `trig64_*`: random arguments in six formats of each type, small
  arguments, arguments beside the multiples of \\( \pi / 2 \\); the faithful
  bound is checked against the reference, and the symmetries between the modes.
  `trig64_narrow_*`: a value of 32 bits gives, through the 64-bit type of the
  same format, the result of the 32-bit function or its neighbour.
- Grid test `grid_trig64`: every `F` and every `D`, every mode; the six results
  of one argument checked against each other.
- Exhaustive test `trig64_small_arguments`: every raw value of a range around
  zero, in small formats and in the finest.
- Kani harnesses `trig64_reduce_total`, `trig64_series_total`, `trig64_zero` and
  `trig64_small_total`: see [Proofs and their limits](../guide/proofs.md).
- The pair and the turns. Unit tests in `src/trig64.rs`:
  `inverse_powers_of_ten`, `binary_turns_reduce_exactly`,
  `decimal_turns_reduce_within_the_bound`, `quarter_turns_are_exact`,
  `turns_round_once_in_every_mode` (one column per mode) and
  `the_pair_is_the_two_calls`. Oracle tests `turns64_*` (the contract against
  the reference in turns, the pairs, the period, the symmetries, the quarter
  shift) and `trig64_narrow_*` (`turns`: the 32-bit result or its neighbour).
  Grid test `grid_turns64`: every `F` and every `D`, every mode. Kani harnesses
  `turns64_fx_reduce_total`, `turns64_quarters_exact` and `turns64_small_total`.
