# Error propagation

Each rounded operation is exact up to one rounding. A computation chains several
of them, and the question becomes: how far from the true result can the final
value be? This chapter gives the rules for adding up the contributions, and the
condition under which the final decimal output is the correctly rounded true
value.

## One operation

Write \\( u \\) for the unit of a rounding: \\( u = \tfrac{1}{2} \\) for a
nearest mode and \\( u = 1 \\) for a directed mode (where the bound is strict).
An operation whose result has step \\( s \\) returns the exact result of its
inputs plus an error \\( \delta \\) with

\\[ \lvert \delta \rvert \le u \cdot s. \\]

For the exact operations (sum, difference, product with an integer, widening
rescale, an exact conversion) \\( \delta = 0 \\).

## Chaining

Let \\( \tilde{x} = x + e_x \\) and \\( \tilde{y} = y + e_y \\) be computed
values with their accumulated errors.

| Operation                                                    | Error of the result                                                  |
| ------------------------------------------------------------ | -------------------------------------------------------------------- |
| \\( \tilde{x} \pm \tilde{y} \\)                              | \\( e_x \pm e_y \\)                                                  |
| \\( k \tilde{x} \\), integer \\( k \\)                       | \\( k e_x \\)                                                        |
| \\( \tilde{x} \tilde{y} \\), rounded                         | \\( x e_y + y e_x + e_x e_y + \delta \\)                             |
| \\( \tilde{x} / \tilde{y} \\), rounded                       | \\( \approx (e_x - (x/y) e_y) / y + \delta \\) for small \\( e_y \\) |
| conversion, rescale                                          | \\( e_x + \delta \\)                                                 |
| \\( \tilde{x} \tilde{y} + \tilde{z} \\) by `checked_mul_add` | \\( x e_y + y e_x + e_x e_y + e_z + \delta \\)                       |

Three practical consequences:

- **Sums do not add error.** They only carry forward what their inputs had. A
  sum of \\( n \\) rounded terms can be off by \\( n \\) times the error of one
  term.
- **A multiplication scales the incoming error by the other factor.**
  Multiplying by a gain of magnitude at most 1 does not amplify; multiplying by
  100 amplifies a hundredfold.
- **A division by a small number amplifies.** The factor is \\( 1 / \lvert y
  \rvert \\).

`checked_mul_add` adds one \\( \delta \\), as the product alone does: the addend
is a whole number of steps, so adding it before the rounding costs nothing. What
changes is where the mode applies (to the sum) and that only the sum has to fit.

### One rounding in place of n

A sum of products computed term by term, \\( \sum_i \operatorname{round}(x_i
y_i) \\), carries one \\( \delta \\) per term: up to \\( n \\) steps in a
directed mode and \\( n / 2 \\) in a nearest one. `checked_dot` forms each \\(
x_i y_i \\) with all its digits, which is an integer at twice the scale, adds
these integers exactly, and rounds the total once:

\\[ \operatorname{round}\Bigl(\sum_i x_i y_i\Bigr) = \sum_i x_i y_i + \delta.
\\]

Nothing is lost before the rounding because nothing is rounded before it, so the
error is one \\( \delta \\) whatever \\( n \\). On the 32-bit types the total is
held in 128 bits, which no slice can fill: a product is at most \\( 2^{62} \\)
and a slice holds fewer than \\( 2^{61} \\) values. On the 64-bit types a
product reaches \\( 2^{126} \\), so the accumulator keeps the total modulo \\(
2^{128} \\) and counts how often it went round: the total is in range exactly
when that count is back to zero. Either way no bound on the length is needed.
`checked_sum` adds the values themselves, which are not rounded at all.

A bound for a whole computation is obtained by applying the table from the
inputs to the output, with the worst-case magnitudes of the quantities involved.

## The decimal output

Suppose the computation ends in binary with a value \\( \tilde{w} = w + E \\),
where \\( w \\) is the true result and \\( \lvert E \rvert \le E_{\max} \\). It
is converted to `Dec32<D>` with a nearest mode. Then:

**The output is within \\( \tfrac{1}{2} \cdot 10^{-D} + E_{\max} \\) of the true
value.**

**The output equals the correctly rounded true value whenever \\( w \\) is
farther than \\( E_{\max} \\) from every rounding boundary**, that is from every
odd multiple of \\( \tfrac{1}{2} \cdot 10^{-D} \\).

_Proof._ If no boundary lies within \\( E_{\max} \\) of \\( w \\), then \\( w
\\) and \\( \tilde{w} \\) are on the same side of every boundary, hence round to
the same decimal. ∎

When \\( w \\) is closer than \\( E_{\max} \\) to a boundary, the output may be
either of the two neighbouring decimals. Both are within \\( \tfrac{1}{2} \cdot
10^{-D} + E_{\max} \\) of the truth; no finite precision can do better in
general. What a larger \\( F \\) buys is a smaller \\( E_{\max} \\), so a
narrower zone in which this can happen.

The [round trip theorem](round-trip.md) is the special case of no computation:
\\( w \\) is itself a decimal, at distance \\( \tfrac{1}{2} \cdot 10^{-D} \\)
from the nearest boundary, and the only error is that of the first conversion,
at most \\( 2^{-(F+1)} \\) for a nearest mode and strictly below \\( 2^{-F} \\)
for a directed one. Requiring it to stay below \\( \tfrac{1}{2} \cdot 10^{-D}
\\) gives \\( 10^D \lt 2^F \\) and \\( 2 \cdot 10^D \le 2^F \\) respectively.

## Worked example

Halve a speed given with two digits, in `Fx32<24>`, to nearest throughout.

```rust
use safenum::{Dec32, Fx32, Rounding};

let m = Rounding::NearestTiesEven;
let speed = Dec32::<2>::from_raw(1234); // 12.34
let x: Fx32<24> = speed.checked_to_fx(m).unwrap();
let half = Fx32::<24>::from_raw(1 << 23); // 0.5, exact
let y = x.checked_mul(half, m).unwrap();
let out: Dec32<2> = y.checked_to_dec(m).unwrap();
assert_eq!(out.raw(), 617); // 6.17
```

| Step                   | Error added              | Accumulated bound                                       |
| ---------------------- | ------------------------ | ------------------------------------------------------- |
| 12.34 to `Fx32<24>`    | \\( \le 2^{-25} \\)      | \\( 2^{-25} \\)                                         |
| constant 0.5           | 0 (it is \\( 2^{-1} \\)) |                                                         |
| multiply               | \\( \le 2^{-25} \\)      | \\( 0.5 \cdot 2^{-25} + 2^{-25} = 1.5 \cdot 2^{-25} \\) |
| to `Dec32<2>`, nearest | final rounding           | \\( E_{\max} \approx 4.5 \cdot 10^{-8} \\)              |

The true result is 6.17, which is 0.005 away from the nearest boundary, far more
than \\( 4.5 \cdot 10^{-8} \\): the output is 6.17 exactly. The same argument
holds for every two-digit input whose half is a two-digit decimal. For an odd
raw input such as 12.35 the true half 6.175 is itself a boundary, and the output
is one of 6.17 and 6.18.

If exactness on such ties matters, do not go through binary: halving a decimal
is `checked_div_int(2, mode)`, one rounding of the exact value, with the tie
resolved by the mode you chose.

## Rules of thumb

- For a sum of products (a weighted sum, a filter tap line, a polynomial in
  Horner form unrolled), use `checked_dot`: one rounding in place of one per
  term.
- Keep decimal quantities in `Dec32` as long as the operations are sums,
  comparisons, integer factors and decimal products. They are exact or rounded
  once.
- Cross to `Fx32` for a computation, and cross back once at the end.
- Use `NearestTiesEven` inside the computation unless a direction is required.
- Choose \\( F \\) so that the accumulated \\( E_{\max} \\) is a small fraction
  of \\( \tfrac{1}{2} \cdot 10^{-D} \\). Each additional bit halves it.
- A directed bound survives a chain only if every step rounds in a compatible
  direction. With non-negative quantities, `Floor` at every step gives a result
  that is never above the true value as long as the steps are sums and products,
  which do not decrease when an operand grows. A quantity that is subtracted or
  that divides must be rounded the other way (`Ceil`): 1.00 / 3.00 floors to
  0.33 in `Dec32<2>`, and 1.00 / 0.33 then floors to 3.03, above the true
  value 3.
