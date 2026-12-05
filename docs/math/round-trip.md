# The round trip

A decimal quantity is converted to binary, used, and converted back. If nothing
was done to it in between, does it come back unchanged? The answer is a
condition on the two formats, and it is the main criterion for choosing \\( F
\\).

## Theorem

Let \\( v = r \cdot 10^{-D} \\) be a value of `Dec32<D>`. Convert it to
`Fx32<F>` with mode \\( \rho_1 \\), and suppose the result is in range. Convert
that back to `Dec32<D>` with a **nearest** mode \\( \rho_2 \\). The result is
\\( v \\) again, provided that

- \\( 10^D \lt 2^F \\), if \\( \rho_1 \\) is a nearest mode; or
- \\( 2 \cdot 10^D \le 2^F \\), if \\( \rho_1 \\) is a directed mode.

For \\( D = 0 \\) the round trip is the identity for every \\( F \\) and every
pair of modes.

_Proof._ Put \\( x = r \cdot 2^F / 10^D \\) and \\( y = \rho_1(x) \\), and let
\\( \varepsilon = y - x \\). The way back rounds

\\[ z = \frac{y \cdot 10^D}{2^F} = \frac{(x + \varepsilon) \cdot 10^D}{2^F} =
r + \varepsilon \cdot \frac{10^D}{2^F}. \\]

If \\( \rho_1 \\) is a nearest mode then \\( \lvert \varepsilon \rvert \le
\tfrac{1}{2} \\) (R3), and with \\( 10^D \lt 2^F \\),

\\[ \lvert z - r \rvert \le \frac{1}{2} \cdot \frac{10^D}{2^F} \lt \frac{1}{2}.
\\]

If \\( \rho_1 \\) is directed then \\( \lvert \varepsilon \rvert \lt 1 \\), and
with \\( 2 \cdot 10^D \le 2^F \\),

\\[ \lvert z - r \rvert \lt \frac{10^D}{2^F} \le \frac{1}{2}. \\]

In both cases \\( z \\) is strictly closer than one half to the integer \\( r
\\). So \\( r \\) is its nearest integer and \\( z \\) is not a tie: every
nearest mode returns \\( \rho_2(z) = r \\). The result is in range since \\( r
\\) is.

For \\( D = 0 \\), \\( x = r \cdot 2^F \\) is an integer, so \\( \varepsilon = 0
\\) and \\( z = r \\). ∎

The theorem says nothing when the way back uses a directed mode, and rightly: if
the way there rounded down by any amount, a `Floor` on the way back lands one
decimal step below. A directed way back is at most one step off.

## The conditions are needed

**Below \\( 10^D \\).** If \\( 2^F \lt 10^D \\) the binary grid is coarser than
the decimal one, and two decimal values must share a binary value. With \\( D =
2 \\), \\( F = 6 \\): 0.01 and 0.02 both convert to \\( 1/64 \\). No way back
can return both.

**Between \\( 10^D \\) and \\( 2 \cdot 10^D \\), directed way there.** With \\(
D = 2 \\), \\( F = 7 \\) (\\( 100 \lt 128 \lt 200 \\)), take 0.03. Then \\( x =
3 \cdot 128 / 100 = 3.84 \\). To nearest it becomes \\( 4/128 \\), which comes
back as 0.03. With `Floor` it becomes \\( 3/128 = 0.0234... \\), whose nearest
two-digit decimal is 0.02.

## Smallest F for each D

| \\( D \\) | Smallest \\( F \\), nearest way there | Smallest \\( F \\), directed way there | Range of that `Fx32<F>` (nearest)         |
| --------- | ------------------------------------- | -------------------------------------- | ----------------------------------------- |
| 0         | 0                                     | 0                                      | \\( \pm 2^{31} \\)                        |
| 1         | 4                                     | 5                                      | \\( \pm 2^{27} \approx 1.3 \cdot 10^8 \\) |
| 2         | 7                                     | 8                                      | \\( \pm 2^{24} \approx 1.7 \cdot 10^7 \\) |
| 3         | 10                                    | 11                                     | \\( \pm 2^{21} \approx 2.1 \cdot 10^6 \\) |
| 4         | 14                                    | 15                                     | \\( \pm 2^{17} = 131072 \\)               |
| 5         | 17                                    | 18                                     | \\( \pm 2^{14} = 16384 \\)                |
| 6         | 20                                    | 21                                     | \\( \pm 2^{11} = 2048 \\)                 |
| 7         | 24                                    | 25                                     | \\( \pm 2^{7} = 128 \\)                   |
| 8         | 27                                    | 28                                     | \\( \pm 2^{4} = 16 \\)                    |
| 9         | 30                                    | none (it would be 31)                  | \\( \pm 2 \\)                             |

Each decimal digit costs a little more than three bits (\\( \log_2 10 \approx
3.32 \\)). The table also shows the price: the bits spent on the fraction are
taken from the range. A two-digit decimal up to 128 round-trips through
`Fx32<24>` with a margin of seventeen bits; a seven-digit decimal needs all 24
fractional bits and leaves no margin.

A larger \\( F \\) than the minimum is not wasted. The margin is what absorbs
the rounding errors of the computation done in binary, as the
[next chapter](errors.md) shows.

## The mirror statement

Exchanging the roles gives the same theorem for binary values: `Fx32<F>` to
`Dec32<D>` and back is the identity, when the way back rounds to nearest, if \\(
2^F \lt 10^D \\) (nearest way there) or \\( 2 \cdot 2^F \le 10^D \\) (directed
way there). For \\( F = 0 \\) it always is.

The two conditions exclude each other: apart from \\( D = F = 0 \\), a pair of
formats can be lossless in one direction only. One of the two representations is
the reference and the other is a working copy. In this library's intended use
the decimal is the reference: signals and thresholds are specified in decimal,
and binary is where arithmetic happens.

```rust
use safenum::{Dec32, Fx32, Rounding};

// D = 2, F = 24: every in-range decimal comes back, whatever the modes
// there, as long as the way back is to nearest.
for raw in [-12_800, -1, 0, 1, 3, 1234, 12_799] {
    let x = Dec32::<2>::from_raw(raw);
    let y: Fx32<24> = x.checked_to_fx(Rounding::Floor).unwrap();
    assert_eq!(y.checked_to_dec::<2>(Rounding::NearestTiesEven), Some(x));
}

// D = 2, F = 7 with Floor: 0.03 comes back as 0.02.
let x = Dec32::<2>::from_raw(3);
let y: Fx32<7> = x.saturating_to_fx(Rounding::Floor);
assert_eq!(y.saturating_to_dec::<2>(Rounding::NearestTiesEven).raw(), 2);
```
