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

Thirty-two iterations whatever the input, each made of at most two additions,
one comparison, two shifts and at most one subtraction. No division. The binary
type forms \\( N \\) with a shift, the decimal type with one multiplication by a
constant.

## On 64 bits

`Dec64` and `Fx64` have the same square root, correctly rounded, from the same
loop on a 128-bit radicand with 64 steps: [The 64-bit types](wide.md), W7.

## Checked by

- Unit tests `isqrt_rem_table`, `isqrt_rem_small`, `isqrt_rem_large`,
  `sqrt_round_table` (`src/convert.rs`) and `sqrt_known_values` (`src/fx.rs`,
  `src/dec.rs`).
- Oracle tests `sqrt_*`: random raw values and modes in five formats of each
  type, against the definition.
- Grid test `grid_sqrt`: every `F` and every `D`, against a root found by
  bisection, with exact squares and monotonicity.
- Exhaustive tests `sqrt_small_raws` (every raw value below \\( 2^{18} \\) in
  four formats, every mode) and `sqrt_top_of_range`.
- Kani harnesses `isqrt_rem_definition`, `isqrt_rem_high_radicands`,
  `fx8_sqrt_correctly_rounded`, `dec2_sqrt_correctly_rounded` (16-bit inputs)
  and `sqrt_total` (every 32-bit input, widest formats, no panic).
