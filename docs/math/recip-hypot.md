# Reciprocal and hypotenuse

Two more algebraic functions under the [precision contract](functions.md). Both
are correctly rounded: the result is the true value, rounded once.

## Reciprocal

Let \\( x = a / S \\) with raw integer \\( a \ne 0 \\) and scale \\( S \\). The
raw integer of \\( 1 / x \\) is

\\[ \frac{1}{x} \cdot S = \frac{S^2}{a}, \\]

and `checked_recip(mode)` returns \\( \operatorname{round}_m (S^2 / a) \\),
computed by [rounded division](division.md). The numerator is a constant of the
format: \\( S^2 \le 2^{60} \\) in binary and \\( S^2 \le 10^{18} \\) in decimal,
both within a signed 64-bit integer.

```rust
use safenum::{Dec32, Rounding};

let three: Dec32<4> = "3".parse().unwrap();
let lo = three.checked_recip(Rounding::Floor).unwrap();
let hi = three.checked_recip(Rounding::Ceil).unwrap();
assert_eq!(lo.to_string(), "0.3333");
assert_eq!(hi.to_string(), "0.3334");
```

It returns `None` in two cases:

- **Zero.** There is no value to return.
- **A result that does not fit.** The reciprocal of a small value is large: in
  `Fx32<16>` the reciprocal of one raw step is \\( 2^{32} \\) steps. Whether a
  reciprocal fits does not depend on the mode: no quotient \\( S^2 / a \\) falls
  strictly between the last value of the range and the next integer.

The error is that of one division: at most half a step for a nearest mode,
strictly less than one step for a directed mode. Ties can occur and follow the
mode. On each side of zero \\( 1 / x \\) decreases as \\( x \\) grows, and
rounding preserves order, so the result never increases.

The reciprocal is exact only when \\( a \\) divides \\( S^2 \\). A second
reciprocal does not, in general, return the starting value: \\( 1 / (1 / x) \\)
carries the error of the first rounding, scaled by \\( x^2 \\) to first order,
plus the second rounding (see [error propagation](errors.md)).

## Hypotenuse

For two values \\( x = a / S \\) and \\( y = b / S \\) in the same format,

\\[ \sqrt{x^2 + y^2} \cdot S = \sqrt{a^2 + b^2}. \\]

The scale cancels: the raw result is the root of the sum of the raw squares,
whatever the format. `checked_hypot(rhs, mode)` returns

\\[ r = \operatorname{round}_m \left( \sqrt{a^2 + b^2} \right), \\]

using the same integer root as the [square root](sqrt.md), with the same
rounding rule and the same absence of ties.

```rust
use safenum::{Fx32, Rounding};

let q = |i| Fx32::<16>::checked_from_int(i).unwrap();
assert_eq!(q(3).checked_hypot(q(4), Rounding::NearestTiesEven), Some(q(5)));
```

**No intermediate overflow.** Each square is at most \\( 2^{62} \\), so the sum
is at most \\( 2^{63} \\) and fits an unsigned 64-bit integer. This is the point
of a dedicated operation: squaring, adding and taking the root with the ordinary
operations would round twice before the root and overflow for values whose
hypotenuse is perfectly representable.

**No loss for small values.** The squares are exact integers, not rounded
products, so two values of a few raw steps still give a correctly rounded
result.

**Range.** The result can exceed the largest value: the hypotenuse of two large
values, or of the most negative value with anything. `None` is returned when the
rounded result does not fit. Because the check is on the rounded result, a true
length just above the largest value still succeeds with `Floor` and fails with
`Ceil`.

Properties, for every mode:

- **Symmetric and sign-free**: the result depends on \\( a^2 + b^2 \\) only, so
  the order and the signs of the two values do not matter.
- **Not below either leg**: \\( \sqrt{a^2 + b^2} \ge \lvert a \rvert \\), and
  \\( \lvert a \rvert \\) is an integer, so every rounding of the root is at
  least \\( \lvert a \rvert \\). The same holds for \\( b \\).
- **Exact on Pythagorean triples**, and equal to \\( \lvert a \rvert \\) when
  \\( b = 0 \\): the sum is then a perfect square.
- **Never decreasing** when the magnitude of either value grows: the sum of
  squares grows, and the rounded root preserves order.

The error is that of the square root: strictly less than half a step for a
nearest mode, strictly less than one step for a directed mode.

## Cost

The reciprocal is one 64-bit division by the raw value. The hypotenuse is two
multiplications, one addition and the steps of the integer root, one per bit of
the result (32 at most).

The 64-bit types have the same two functions with the same guarantees, on
integers twice as wide: [The 64-bit types](wide.md), W8 and W9.

## Checked by

- Unit tests `recip_known_values` and `hypot_known_values` (`src/fx.rs`,
  `src/dec.rs`).
- Oracle tests `rh_*`: random raw values and modes in five formats of each type;
  for the hypotenuse, a `None` is checked to be a true overflow.
- Grid tests `grid_recip` (every `F` and every `D`, with the order on each side
  of zero) and `grid_hypot` (against a root found by bisection, with symmetry).
- Exhaustive tests `recip_small_raws` and `hypot_small_raws`.
- Kani harnesses `recip_total` (every 32-bit raw value: no panic, `None` exactly
  for zero or out of range, sign of the result), `hypot_correctly_rounded_8`
  (8-bit legs, every mode, both types) and `hypot_total` (one leg a multiple of
  \( 2^{16} \) over the whole range, the other an extreme or small value, both
  types: no panic, result not below the first leg).
