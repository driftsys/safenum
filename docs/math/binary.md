# Binary arithmetic

`Fx32<F>` holds \\( v = r \cdot 2^{-F} \\). The exact operations (sum,
difference, negation, comparison, product with an integer, widening rescale) are
the same integer identities as for decimals and are not repeated here. This
chapter covers what is specific to binary: multiplication and division.

Notation as before: \\( a \\), \\( b \\) are raw values, \\( \rho \\) the mode,
\\( \operatorname{fit} \\) the range check and \\( \operatorname{sat} \\) the
clamp to the `i32` range.

## Naming the formats

The library counts the sign bit in the integer part. `Fx32<24>` has 8 integer
bits including the sign and 24 fractional bits: it is "Q8.24". ARM's \\( Qm.n
\\) notation does not count the sign, so the same format is ARM "Q7.24". The
only parameter is \\( F \\), the number of fractional bits; the integer part is
whatever remains of the 32 bits.

## Multiplication

For \\( x = a \cdot 2^{-F} \\) and \\( y = b \cdot 2^{-F} \\),

\\[ x y = a b \cdot 2^{-2F} = \frac{a b}{2^F} \cdot 2^{-F}. \\]

The raw result is therefore

\\[ c = \rho\left(\frac{a b}{2^F}\right). \\]

`checked_mul` returns \\( \operatorname{fit}(c) \\) and `saturating_mul` returns
\\( \operatorname{sat}(c) \\).

- **Intermediate.** \\( \lvert a b \rvert \le 2^{62} \\) fits in `i64`.
- **Division.** By \\( 2^F \\): a shift (see
  [Rounded division](division.md#dividing-by-a-power-of-two)).
- **Error.** One rounding: \\( \lvert c \cdot 2^{-F} - x y \rvert \\) is below
  \\( 2^{-F} \\) for a directed mode and at most \\( 2^{-(F+1)} \\) for a
  nearest mode.

## Division

\\[ \frac{x}{y} = \frac{a}{b} = \frac{a \cdot 2^F}{b} \cdot 2^{-F}, \qquad c =
\rho\left(\frac{a \cdot 2^F}{b}\right). \\]

`checked_div` returns \\( \operatorname{fit}(c) \\), and `None` when \\( b = 0
\\). The numerator satisfies \\( \lvert a \cdot 2^F \rvert \le 2^{31} \cdot
2^{30} = 2^{61} \\). The quotient is rounded once; the error bound is the same
as for multiplication.

A quotient can be far outside the range (dividing by a small number).
`saturating_div` clamps it to the end of the range on the side of its sign; it
still returns `None` on a zero divisor, where there is no sign to clamp by.

## Mixed formats

Real computations rarely keep one format. A gain in Q2.30 multiplies a signal in
Q16.16; a distance divided by a time gives a speed with a different range. Three
operations take two formats in and produce a third, chosen by the caller. Let
\\( x = a \cdot 2^{-F} \\), \\( y = b \cdot 2^{-G} \\) and let the result have
\\( H \\) fractional bits.

**Product.**

\\[ c = \rho\left(a b \cdot 2^{H - F - G}\right). \\]

If \\( H \ge F + G \\) the product is exact. Otherwise the exact \\( 2^{62}
\\)-bounded integer \\( a b \\) is shifted right by \\( F + G - H \\) bits with
one rounding. `saturating_mul_to` and `checked_mul_to`.

**Quotient.**

\\[ c = \rho\left(\frac{a \cdot 2^{H + G - F}}{b}\right). \\]

The exponent \\( e = H + G - F \\) lies between -30 and 60.

- If \\( e \ge 0 \\) the numerator \\( a \cdot 2^e \\) is formed first. If it
  does not fit in 64 bits, its magnitude is at least \\( 2^{63} \\); dividing by
  \\( \lvert b \rvert \le 2^{31} \\) leaves at least \\( 2^{32} \\), outside the
  `i32` range. The result would be `None` anyway, so `None` is returned without
  computing anything wider.
- If \\( e \lt 0 \\) the divisor is scaled instead: \\( c = \rho(a / (b \cdot
  2^{-e})) \\), with \\( \lvert b \cdot 2^{-e} \rvert \le 2^{61} \\).

In both cases the exact quotient is rounded once. `checked_div_to`.

**Clamped quotient.** `saturating_div_to` returns \\( \operatorname{sat}(c) \\)
for the same \\( c \\). In the first case above, a numerator outside 64 bits
means \\( \lvert c \rvert \ge 2^{32} \\): the result is the end of the range on
the side of the sign of \\( a b \\), and nothing wider is computed. The one
quotient of 64-bit integers that is not a 64-bit integer, \\( -2^{63} / -1 \\),
is positive and clamps to the maximum. A zero divisor is different in kind: \\(
a / 0 \\) lies beyond neither end, so the function returns `None` there and only
there. This is why the clamped quotient is an `Option` while the clamped product
is not.

```rust
use safenum::{Fx32, Rounding};

// 300 m in Q24.8, 8 s in Q16.16, speed in Q20.12.
let distance = Fx32::<8>::from_raw(300 << 8);
let time = Fx32::<16>::from_raw(8 << 16);
let speed: Option<Fx32<12>> = distance.checked_div_to(time, Rounding::NearestTiesEven);
assert_eq!(speed, Some(Fx32::from_raw(37 << 12 | 1 << 11))); // 37.5

// Back to a distance over 2 s, in the original format.
let two = Fx32::<16>::from_raw(2 << 16);
let d: Fx32<8> = speed.unwrap().saturating_mul_to(two, Rounding::NearestTiesEven);
assert_eq!(d, Fx32::from_raw(75 << 8));
```

## Changing the number of bits

`checked_rescale` to \\( F' \ge F \\) multiplies the raw value by \\( 2^{F' - F}
\\): exact, `None` if it leaves the range. To \\( F' \lt F \\) it computes \\(
\rho(a / 2^{F - F'}) \\): one rounding, always in range.

`round_to_int` is \\( \rho(a / 2^F) \\).
