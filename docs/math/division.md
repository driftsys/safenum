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

When \\( d = 10^k \\) the divisor is known when the program is compiled, and the
division is replaced by a multiplication. A compiler does this by itself for a
divisor of the width of the processor. For a 64-bit dividend on a 32-bit
processor it does not: it calls a software division, and for a 128-bit dividend
a loop of one step per bit. The library therefore carries the multiplier itself
(`Divisor` in `src/convert.rs`), computed in a constant of each format. The
rounding that follows is the one above, on the magnitudes of the operands.

### A 64-bit dividend

Let \\( 1 \le d \le 2^{63} \\), and let \\( l \\) be the number of bits of \\( d
\- 1 \\), so that \\( 2^{l-1} < d \le 2^l \\). Take

\\[ m = \left\lceil \frac{2^{64+l}}{d} \right\rceil. \\]

**Claim.** For every \\( 0 \le n < 2^{64} \\), \\( \lfloor n / d \rfloor =
\lfloor n m / 2^{64+l} \rfloor \\).

**Proof.** Write \\( m d = 2^{64+l} + e \\); by the definition of \\( m \\), \\(
0 \le e < d \le 2^l \\). Then

\\[ \frac{n m}{2^{64+l}} = \frac{n}{d} + \frac{n e}{d \cdot 2^{64+l}}, \qquad 0
\le \frac{n e}{d \cdot 2^{64+l}} < \frac{2^{64} \cdot 2^l}{d \cdot 2^{64+l}} =
\frac{1}{d}. \\]

With \\( n = q d + r \\) and \\( 0 \le r \le d - 1 \\), the left side lies in
\\( [q + r/d, q + (r + 1)/d) \\), which is inside \\( [q, q + 1) \\). Its floor
is \\( q \\). ∎

This is theorem 4.2 of Granlund and Montgomery, "Division by invariant integers
using multiplication" (1994), for a 64-bit word.

The multiplier has 65 bits: \\( 2^{64} \le m < 2^{65} \\), since \\( 2^{l-1} < d
\le 2^l \\). The code keeps \\( m_0 = m - 2^{64} \\) and computes

\\[ t = \left\lfloor \frac{n m_0}{2^{64}} \right\rfloor, \qquad \left\lfloor
\frac{n m}{2^{64}} \right\rfloor = n + t, \qquad q = \left\lfloor \frac{n +
t}{2^l} \right\rfloor. \\]

The sum \\( n + t \\) may need 65 bits, so it is halved first: since \\( t \le n
\\), \\( \lfloor (n + t)/2 \rfloor = \lfloor (n - t)/2 \rfloor + t \\), and the
remaining shift is by \\( l - 1 \\). For \\( d = 1 \\), \\( l = 0 \\) and \\(
m_0 = 0 \\): the quotient is \\( n \\). The remainder is \\( n - q d \\).

The cost is one 64-by-64 multiplication for \\( t \\) (four 32-bit
multiplications) and one for \\( q d \\), whatever the operands.

### A 128-bit dividend

The 64-bit types divide a 128-bit product by \\( 10^D \\). The division is done
as on paper, in base \\( 2^{64} \\): the divisor is shifted left until its top
bit is set, the dividend by as much (it then has three digits, the first below
the divisor), and two steps each divide two digits by one. Each step is
algorithm 4 of Möller and Granlund, "Improved division by invariant integers"
(2011): with \\( v = \lfloor (2^{128} - 1) / d' \rfloor - 2^{64} \\) the
reciprocal of the shifted divisor \\( d' \\), the high half of \\( v u_1 + u_1
2^{64} + u_0 \\), plus one, estimates the quotient digit to within one in either
direction, and two comparisons of the remainder settle it. Their theorem 2
proves the estimate; it is not reproduced here.

The cost is two steps of two multiplications each, whatever the operands,
against up to 128 steps of the loop it replaces.

### What checks it

- Unit tests in `src/convert.rs` compare both divisions with `/` and `%`, and
  both roundings with `div_round_pos` and `div_round_wide`, for every power of
  ten from \\( 10^0 \\) to \\( 10^{18} \\) and the ends of the range of the
  divisor, on dividends at the multiples of the divisor, at the ends of the
  range and on a fixed pseudo-random sequence.
- Harnesses prove \\( q d + r = n \\) and \\( r < d \\) for \\( d = 1 \\) and
  \\( d = 10^{18} \\) on every 64-bit dividend, and on bounded dividends for \\(
  10^9 \\) and for the 128-bit division: the solver's cost grows with the range
  of the quotient ([Proofs](../guide/proofs.md) gives each domain).
- The operations built on them keep their own tests, unchanged. Their own proofs
  see the plain division in place of the multiplier, and so establish the
  operation given that the two agree.

## Dividing 128 bits by a run-time value

The quotients of the 64-bit types divide a 128-bit numerator by a 64-bit value
known only when the program runs. The same long division applies; only the
reciprocal \\( v \\) has to be computed without dividing. It is algorithm 3 of
Möller and Granlund (2011): a table of 256 entries, indexed by the top nine bits
of the shifted divisor, gives eleven bits of \\( v \\); three steps of Newton's
iteration bring it to 21, 34 and 63 bits, and a last multiplication by the
divisor corrects it to the exact value. The table is computed when the library
is compiled, from its definition \\( \lfloor (2^{19} - 3 \cdot 2^8) / d_9
\rfloor \\).

The cost is about 360 instructions whatever the operands, against a loop of up
to 128 steps.

What checks it: the unit test `reciprocal_of_is_exact` compares the computed
reciprocal with the one a 128-bit division gives, at both ends of each of the
256 intervals of the table, on 20,000 pseudo-random divisors, each at eight
shifts, and for every divisor up to 70,000.
`div_round_wide_run_matches_div_round_wide` compares the rounded quotient with
the plain 128-bit division in every mode. Two harnesses prove the same on 8-bit
operands. The correctness of the iteration for every divisor is the theorem of
the paper; it is not reproduced here and not proved by a harness.

A 64-bit numerator divided by a run-time value still uses the general algorithm.

## Cost

On a 32-bit processor:

| Divisor                    | Dividend | Operation                                                            | Used by                                                                                   |
| -------------------------- | -------- | -------------------------------------------------------------------- | ----------------------------------------------------------------------------------------- |
| \\( 2^k \\)                | any      | shift and mask                                                       | every binary multiplication and rescale; binary to decimal                                |
| \\( 10^k \\), compile-time | 32 bits  | the compiler's 32-bit multiplication                                 | `Dec32::round_to_int`, `Dec32::checked_rescale`                                           |
| \\( 10^k \\), compile-time | 64 bits  | two 64-bit multiplications                                           | `Dec32` product and conversion to binary; `Dec64::round_to_int`, `Dec64::checked_rescale` |
| \\( 10^k \\), compile-time | 128 bits | four 64-bit multiplications                                          | `Dec64` product and conversion to binary                                                  |
| run-time value             | 64 bits  | one software 64-bit division                                         | `checked_div`, `checked_div_to`, `saturating_div`, `saturating_div_to`, `checked_div_int` |
| run-time value             | 128 bits | a reciprocal by Newton's iteration, then four 64-bit multiplications | the quotients of the 64-bit types                                                         |

[What an operation costs](../guide/cost.md) gives the measured counts.
