# Rounded division

All rounding in the library is one operation: divide two integers and round the
exact quotient.

\\[ \operatorname{div\\_round}(n, d, \rho) = \rho\left(\frac{n}{d}\right),
\qquad d \ne 0. \\]

Multiplying two fixed-point numbers, changing the number of digits, converting
between decimal and binary: each of them computes an exact integer numerator and
an exact integer denominator, and ends with this division. Its correctness is
therefore the correctness of the whole library, and it is the most heavily
checked function in it.

## The textbook formula and why it is not used

The usual way to round a quotient to nearest is \\( (n + d/2) / d \\) with a
truncating division. It has three defects.

1. \\( n + d/2 \\) can overflow although the result is representable.
2. For negative \\( n \\) it rounds ties the wrong way: with \\( n = -5 \\), \\(
   d = 2 \\) it gives \\( (-5 + 1)/2 = -2 \\), which is neither "half away from
   zero" (-3) nor, for \\( n = -7 \\), "half to even".
3. For odd \\( d \\) the term \\( d/2 \\) is itself truncated.

## The algorithm, positive divisor

Let \\( d \gt 0 \\). The processor's division gives the truncated quotient \\( t
\\) and the remainder \\( m = n - t d \\), which has the sign of \\( n \\) and
satisfies \\( \lvert m \rvert \lt d \\).

1. If \\( m = 0 \\) the quotient is exact: return \\( t \\). (Property R1.)
2. Otherwise compute the floor quotient and its remainder: \\[ q = t - [m \lt
   0], \qquad r = m + d \cdot [m \lt 0], \\] so that \\( n = q d + r \\) with
   \\( 0 \lt r \lt d \\). The exact quotient is \\( q + r/d \\), strictly
   between \\( q \\) and \\( q + 1 \\).
3. Select the result:

| Mode              | Result                                                                 |
| ----------------- | ---------------------------------------------------------------------- |
| `Floor`           | \\( q \\)                                                              |
| `Ceil`            | \\( q + 1 \\)                                                          |
| `Trunc`           | \\( t \\)                                                              |
| nearest, no tie   | \\( q \\) if \\( r \lt d - r \\); \\( q + 1 \\) if \\( r \gt d - r \\) |
| `NearestTiesAway` | on \\( r = d - r \\): \\( q + 1 \\) if \\( n \ge 0 \\), else \\( q \\) |
| `NearestTiesEven` | on \\( r = d - r \\): whichever of \\( q \\), \\( q + 1 \\) is even    |
| `NearestTiesUp`   | on \\( r = d - r \\): \\( q + 1 \\)                                    |

The comparison of \\( r \\) with \\( d - r \\) decides on which side of the
midpoint the quotient lies: \\( r \lt d - r \iff r/d \lt \tfrac{1}{2} \\).

**No overflow.** Every intermediate fits in the same 64 bits as the operands.

- \\( \lvert t \rvert \le \lvert n \rvert \\) and \\( \lvert m \rvert \lt d \\).
- Step 2 is reached only when \\( m \ne 0 \\), which requires \\( d \ge 2 \\),
  hence \\( \lvert t \rvert \le 2^{62} \\): neither \\( t - 1 \\) nor \\( q + 1
  \\) can overflow.
- \\( d - r \\) lies in \\( (0, d) \\). The algorithm never forms \\( 2r \\) or
  \\( n + d/2 \\).

## Negative divisor

For \\( d \lt 0 \\) the same comparison is done on the magnitudes \\( \lvert n
\rvert \\) and \\( \lvert d \rvert \\) as unsigned 64-bit integers, which exist
for every `i64` including \\( -2^{63} \\). Write \\( \lvert n \rvert = Q \lvert
d \rvert + R \\). The quotient \\( n/d \\) is negative when \\( n \gt 0 \\) and
positive when \\( n \lt 0 \\); its magnitude is rounded to \\( Q \\) or \\( Q +
1 \\), and each mode translates into "round the magnitude up or not" according
to that sign. For example `Floor` rounds the magnitude up exactly when the
quotient is negative.

## Totality

`div_round` returns `None` in exactly two cases, the two in which no `i64`
answer exists:

- \\( d = 0 \\);
- \\( n = -2^{63} \\) and \\( d = -1 \\), whose quotient is \\( 2^{63} \\).

In every other case it returns the correctly rounded quotient.

```rust
use safenum::{Rounding, div_round};

assert_eq!(div_round(7, 2, Rounding::NearestTiesEven), Some(4)); // 3.5 -> 4
assert_eq!(div_round(5, 2, Rounding::NearestTiesEven), Some(2)); // 2.5 -> 2
assert_eq!(div_round(7, -2, Rounding::Floor), Some(-4)); // -3.5 -> -4
assert_eq!(div_round(1, 0, Rounding::Floor), None);
assert_eq!(div_round(i64::MIN, -1, Rounding::Floor), None);
assert_eq!(div_round(i64::MIN, -2, Rounding::Floor), Some(1 << 62));
```

## Dividing by a power of two

When \\( d = 2^k \\) no division is needed. For a two's-complement integer the
arithmetic right shift is the floor quotient and the low bits are its remainder:

\\[ q = n \gg k = \left\lfloor \frac{n}{2^k} \right\rfloor, \qquad r = n \bmod
2^k = n \mathbin{\\&} (2^k - 1). \\]

The selection is then the table above, with \\( r \\) compared to \\( 2^{k-1}
\\). This is the kernel behind every binary operation. It is proved equal to the
general algorithm for every 64-bit dividend, every shift from 0 to 62 and every
mode.

## Dividing by a power of ten

When \\( d = 10^D \\) the divisor is a constant known at compile time, and the
compiler replaces the division by a multiplication and a shift. The algorithm is
unchanged.

## Cost

| Divisor                    | Hardware operation       | Used by                                                                                   |
| -------------------------- | ------------------------ | ----------------------------------------------------------------------------------------- |
| \\( 2^k \\)                | shift and mask           | every `Fx32` multiplication and rescale; binary to decimal                                |
| \\( 10^k \\), compile-time | multiplication and shift | every `Dec32` rounding; decimal to binary                                                 |
| run-time value             | one 64-bit division      | `checked_div`, `checked_div_to`, `saturating_div`, `saturating_div_to`, `checked_div_int` |
