# The square root

`checked_sqrt` is the first function written under the
[precision contract](functions.md). It is algebraic, so it is correctly rounded:
the result is the true root, rounded once with the requested mode.

## Statement

Let \\( x \ge 0 \\) be a value with raw integer \\( a \\) and scale \\( S \\)
(\\( S = 2^F \\) for `Fx32<F>`, \\( S = 10^D \\) for `Dec32<D>`), so \\( x = a /
S \\). The raw integer of the root is

\\[ \sqrt{x} \cdot S = \sqrt{a / S} \cdot S = \sqrt{a S}. \\]

With \\( N = a S \\), an integer, `checked_sqrt(mode)` returns the raw integer

\\[ r = \operatorname{round}_m \left( \sqrt{N} \right). \\]

For \\( x < 0 \\) it returns `None`. For \\( x \ge 0 \\) it never fails.

```rust
use safenum::{Dec32, Rounding};

let two: Dec32<4> = "2".parse().unwrap();
let lo = two.checked_sqrt(Rounding::Floor).unwrap();
let hi = two.checked_sqrt(Rounding::Ceil).unwrap();
assert_eq!(lo.to_string(), "1.4142");
assert_eq!(hi.to_string(), "1.4143");
```

## Rounding from the integer root

Let \\( q = \lfloor \sqrt{N} \rfloor \\) and \\( \rho = N - q^2 \\), so that \\(
0 \le \rho \le 2q \\). Everything about the rounding is read from \\( \rho \\):

- **Exact.** \\( \sqrt{N} = q \\) if and only if \\( \rho = 0 \\).
- **Directed modes.** `Floor` and `Trunc` return \\( q \\) (the root is not
  negative, so the two agree). `Ceil` returns \\( q + 1 \\) when \\( \rho > 0
  \\), and \\( q \\) otherwise.
- **Nearest modes.** The midpoint between \\( q \\) and \\( q + 1 \\) has the
  square \\( (q + \tfrac{1}{2})^2 = q^2 + q + \tfrac{1}{4} \\). Since \\( N \\)
  is an integer, \\( N > q^2 + q + \tfrac{1}{4} \\) if and only if \\( \rho > q
  \\). The result is \\( q + 1 \\) when \\( \rho > q \\), and \\( q \\)
  otherwise.

**There is no tie.** \\( q^2 + q + \tfrac{1}{4} \\) is not an integer, so \\(
\sqrt{N} \\) is never a midpoint. The three nearest modes therefore return the
same value, and the tie rule is never consulted.

## Why it cannot overflow

The raw integer satisfies \\( a < 2^{31} \\), and \\( S \le 2^{30} \\) in
binary, \\( S \le 10^9 \\) in decimal. In both cases \\( N < 2^{61} \\), which
fits a 64-bit integer, and

\\[ \sqrt{N} < 2^{30.5}, \qquad \lceil 2^{30.5} \rceil = 1518500250 \le
2^{31} - 1. \\]

The root, even rounded up, is a valid raw integer. This is why the only failure
is a negative input.

## Computing the integer root

The kernel `isqrt_rem` finds \\( q \\) and \\( \rho \\) one binary digit at a
time, from bit 31 down to bit 0. Write \\( Q \\) for the digits decided so far
(the lower ones being zero), so that \\( Q^2 \le N < (Q + 2^{k+1})^2 \\) before
bit \\( k \\) is decided, and keep two variables (in the code, \\( \mathit{res}
\\) is named `q`):

\\[ \mathit{rem} = N - Q^2, \qquad \mathit{res} = Q \cdot 2^{k+1} \\]

before the step that decides bit \\( k \\). Setting that bit is allowed when \\(
(Q + 2^k)^2 \le N \\), that is when

\\[ Q \cdot 2^{k+1} + 2^{2k} \le \mathit{rem}, \\]

and the left side is \\( \mathit{res} + 2^{2k} \\). If the test holds, that
amount is subtracted from \\( \mathit{rem} \\) and the bit joins \\( Q \\). In
both cases \\( \mathit{res} \\) is halved (and gains \\( 2^{2k} \\) when the bit
is set) to restore the invariant for bit \\( k - 1 \\). After bit 0, \\(
\mathit{res} = Q = q \\) and \\( \mathit{rem} = \rho \\). Since \\( Q < 2^{32}
\\) is a multiple of \\( 2^{k+1} \\), \\( \mathit{res} \le 2^{62} \\) and the
sum \\( \mathit{res} + 2^{2k} \\) fits 64 bits for every 64-bit \\( N \\).

**Where the loop starts.** While \\( Q = 0 \\) the test reads \\( 2^{2k} \le N
\\): it fails for every \\( k \\) with \\( 4^k \gt N \\), and such a step
changes nothing, \\( \mathit{res} \\) being zero. The loop therefore starts at
the highest power of four that is at most \\( N \\), found from the number of
leading zeros of \\( N \\) (`sqrt_start`), and gives the same \\( q \\) and \\(
\rho \\) as a loop from bit 31. With \\( b \\) the bit length of \\( N \\) (zero
for \\( N = 0 \\)) it runs

\\[ \left\lceil \frac{b}{2} \right\rceil \\]

times: once per bit of the root, 32 times at most, and not at all for zero.

**Two loops.** Before bit \\( k \\) is decided, \\( \mathit{res} \\) is a
multiple of \\( 2^{2k+2} \\), so \\( \mathit{res} + 2^{2k} \\) is a multiple of
\\( 2^{2k} \\). For \\( k \ge 16 \\) that is a multiple of \\( 2^{32} \\): the
comparison with \\( \mathit{rem} \\) is decided by the high 32-bit words, and
the subtraction leaves the low word of \\( \mathit{rem} \\) as it is. The steps
from bit 31 to bit 16 are therefore taken on the high words alone, where they
are the steps of the root of \\( \lfloor N / 2^{32} \rfloor \\), and the steps
from bit 15 down on the whole value. The values of \\( \mathit{res} \\) and \\(
\mathit{rem} \\) after each step are those of one loop; on a 32-bit processor a
step of the first loop costs about a third of a step of the second.

## Error

| Mode                     | Error of the result                                                          |
| ------------------------ | ---------------------------------------------------------------------------- |
| nearest (all three)      | strictly less than half a step                                               |
| `Floor`, `Trunc`, `Ceil` | strictly less than one step: below for `Floor` and `Trunc`, above for `Ceil` |

There is no approximation margin: the only error is the final rounding. Three
consequences:

- **Squares come back exactly.** If \\( x = v^2 \\) with \\( v \ge 0 \\)
  representable, the result is \\( v \\) in every mode.
- **The function is monotonic** in every mode: a larger input never gives a
  smaller result.
- **Directed results bracket the root.** With `Floor`, \\( r^2 \le N \\); with
  `Ceil`, \\( r^2 \ge N \\).

There is nothing to measure against a high-precision reference: the tests check
the definition itself, by squaring the result in wider integers.

## Cost

One iteration per bit of the root, each made of at most two additions, one
comparison, two shifts and at most one subtraction. No division. The binary type
forms \\( N \\) with a shift, the decimal type with one multiplication by a
constant.

The number of iterations depends on the input: \\( \lceil b / 2 \rceil \\) with
\\( b \\) the bit length of \\( N = x S \\), the raw value times the scale.

| Input                                         | \\( N \\)            | Iterations |
| --------------------------------------------- | -------------------- | ---------- |
| zero                                          | 0                    | 0          |
| one step of `Fx32<16>`                        | \\( 2^{16} \\)       | 9          |
| 1.0 in `Fx32<16>`                             | \\( 2^{32} \\)       | 17         |
| 1.00 in `Dec32<2>`                            | \\( 10^4 \\)         | 7          |
| the largest value of `Fx32<30>` or `Dec32<9>` | below \\( 2^{61} \\) | 31         |
| any 64-bit radicand                           | below \\( 2^{64} \\) | 32 at most |

**The worst case is still 32 iterations**, and it is the figure to use for a
time budget. Sixteen of them at most run on the whole value, the others on the
high words, so the worst case costs less than the 32 unrolled steps it replaces.
On `thumbv7em-none-eabi` ([Cost](../guide/cost.md)):

| Instructions                                            | fixed 32 iterations | from the leading bit |
| ------------------------------------------------------- | ------------------- | -------------------- |
| `Fx32<16>` root, mean over the inputs of the cost table | 586                 | 311                  |
| `Fx32<16>` root, most (24 iterations)                   | 595                 | 380                  |
| `Dec32<4>` root, mean                                   | 586                 | 295                  |
| hypotenuse, mean                                        | 587                 | 325                  |
| hypotenuse, most (32 iterations)                        | 596                 | 447                  |

A typical value costs about half; a radicand that fills 64 bits, which only the
hypotenuse of two large legs forms, about a fifth less. The time depends on the
magnitude of the input now: where that must not be observable, this function is
not constant-time (nothing in this library claims to be).

## On 64 bits

`Dec64` and `Fx64` have the same square root, correctly rounded, on a 128-bit
radicand: [The 64-bit types](wide.md), W7. A radicand of one 64-bit word is the
root above. A larger one is not taken digit by digit: the root of its high word
comes from sixteen steps on 32 bits and one 32-bit division, and the root of the
whole value from that one, a 64-bit division and one comparison. Measured on the
same target:

| Instructions, mean (most) | fixed 64 iterations | from the leading bit | by division |
| ------------------------- | ------------------- | -------------------- | ----------- |
| `Fx64::sqrt`              | 2,836               | 1,284 (1,449)        | 626 (724)   |
| `Dec64::sqrt`             | 2,851               | 1,060 (1,309)        | 538 (718)   |
| the 64-bit hypotenuse     | 3,034 (3,318)       | 1,328 (1,629)        | 656 (758)   |

## Checked by

- Unit tests `sqrt_start_is_the_highest_power_of_four` (the start of the loop
  and the number of its steps, for every bit length), `isqrt_rem_table`,
  `isqrt_rem_small`, `isqrt_rem_large`, `sqrt_round_table` (`src/convert.rs`)
  and `sqrt_known_values` (`src/fx.rs`, `src/dec.rs`).
- Oracle tests `sqrt_*`: random raw values and modes in five formats of each
  type, against the definition.
- Grid test `grid_sqrt`: every `F` and every `D`, against a root found by
  bisection, with exact squares and monotonicity.
- Exhaustive tests `sqrt_small_raws` (every raw value below \\( 2^{18} \\) in
  four formats, every mode) and `sqrt_top_of_range`.
- Kani harnesses `isqrt_rem_definition`, `isqrt_rem_high_radicands`,
  `isqrt_rem_two_words` (eight free bits in each 32-bit word),
  `fx8_sqrt_correctly_rounded`, `dec2_sqrt_correctly_rounded` (16-bit inputs)
  and `sqrt_total` (every 32-bit input, widest formats, no panic).
