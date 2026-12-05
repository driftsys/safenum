# Rounding

Every operation of the library that cannot be exact computes an exact rational
number \\( x \\) and then replaces it by an integer. The replacement is chosen
by a `Rounding` mode that the caller passes explicitly. This chapter defines the
six modes and proves the properties the rest of the book relies on.

## Definitions

Write \\( \lfloor x \rfloor \\) for the largest integer not above \\( x \\) and
\\( \lceil x \rceil \\) for the smallest integer not below \\( x \\). A **tie**
is a value exactly halfway between two integers: \\( x - \lfloor x \rfloor =
\tfrac{1}{2} \\).

Three modes are **directed**. They ignore how close the neighbours are.

| Mode    | Result \\( \rho(x) \\)                                                     | In words                |
| ------- | -------------------------------------------------------------------------- | ----------------------- |
| `Floor` | \\( \lfloor x \rfloor \\)                                                  | towards \\( -\infty \\) |
| `Ceil`  | \\( \lceil x \rceil \\)                                                    | towards \\( +\infty \\) |
| `Trunc` | \\( \lfloor x \rfloor \\) if \\( x \ge 0 \\), else \\( \lceil x \rceil \\) | towards zero            |

Three modes round **to nearest**. When \\( x \\) is not a tie they all return
the integer closest to \\( x \\). They differ only on a tie.

| Mode              | On a tie, the result is                      |
| ----------------- | -------------------------------------------- |
| `NearestTiesAway` | the neighbour with the larger magnitude      |
| `NearestTiesEven` | the even neighbour                           |
| `NearestTiesUp`   | the upper neighbour, \\( \lceil x \rceil \\) |

`NearestTiesUp` is the function \\( \lfloor x + \tfrac{1}{2} \rfloor \\), for
every \\( x \\).

| Mode              | -2.5 | -1.5 | -0.5 | -0.3 | 0.3 | 0.5 | 1.5 | 2.5 |
| ----------------- | ---- | ---- | ---- | ---- | --- | --- | --- | --- |
| `Floor`           | -3   | -2   | -1   | -1   | 0   | 0   | 1   | 2   |
| `Ceil`            | -2   | -1   | 0    | 0    | 1   | 1   | 2   | 3   |
| `Trunc`           | -2   | -1   | 0    | 0    | 0   | 0   | 1   | 2   |
| `NearestTiesAway` | -3   | -2   | -1   | 0    | 0   | 1   | 2   | 3   |
| `NearestTiesEven` | -2   | -2   | 0    | 0    | 0   | 0   | 2   | 2   |
| `NearestTiesUp`   | -2   | -1   | 0    | 0    | 0   | 1   | 2   | 3   |

```rust
use safenum::{Rounding, div_round};

// -5 / 2 = -2.5 under each mode.
assert_eq!(div_round(-5, 2, Rounding::Floor), Some(-3));
assert_eq!(div_round(-5, 2, Rounding::Ceil), Some(-2));
assert_eq!(div_round(-5, 2, Rounding::Trunc), Some(-2));
assert_eq!(div_round(-5, 2, Rounding::NearestTiesAway), Some(-3));
assert_eq!(div_round(-5, 2, Rounding::NearestTiesEven), Some(-2));
assert_eq!(div_round(-5, 2, Rounding::NearestTiesUp), Some(-2));
```

## Properties

In the statements below \\( \rho \\) is any of the six modes unless a mode is
named.

### R1. Integers are fixed

If \\( n \\) is an integer then \\( \rho(n) = n \\).

_Proof._ \\( \lfloor n \rfloor = \lceil n \rceil = n \\), and \\( n \\) is its
own nearest integer and is not a tie. ∎

### R2. The result is a neighbour

\\( \rho(x) \in \lbrace \lfloor x \rfloor, \lceil x \rceil \rbrace \\). Hence
\\( \lvert \rho(x) - x \rvert \lt 1 \\) for every mode.

### R3. Error bounds

| Mode          | Bound                                                                                         |
| ------------- | --------------------------------------------------------------------------------------------- |
| `Floor`       | \\( 0 \le x - \rho(x) \lt 1 \\)                                                               |
| `Ceil`        | \\( 0 \le \rho(x) - x \lt 1 \\)                                                               |
| `Trunc`       | \\( \lvert x - \rho(x) \rvert \lt 1 \\) and \\( \lvert \rho(x) \rvert \le \lvert x \rvert \\) |
| nearest modes | \\( \lvert x - \rho(x) \rvert \le \tfrac{1}{2} \\)                                            |

_Proof._ The directed bounds restate the definitions of floor and ceiling. For a
nearest mode, the two neighbours are at distances \\( f \\) and \\( 1 - f \\)
from \\( x \\), where \\( f = x - \lfloor x \rfloor \\); the smaller of the two
is at most one half. ∎

The bound for the nearest modes is attained exactly on ties, and only there.

### R4. Monotonic

If \\( x \le y \\) then \\( \rho(x) \le \rho(y) \\).

_Proof._ Let \\( x \lt y \\). If \\( \lfloor x \rfloor \lt \lfloor y \rfloor \\)
then by R2 \\( \rho(x) \le \lfloor x \rfloor + 1 \le \lfloor y \rfloor \le
\rho(y) \\). Otherwise both lie in one interval \\( [n, n+1) \\). On such an
interval each mode takes the value \\( n \\) up to some point and \\( n + 1 \\)
after it (`Floor` never switches, `Ceil` switches just after \\( n \\), the
nearest modes switch at the midpoint, `Trunc` behaves as `Floor` or `Ceil`
according to the sign of \\( n \\)). So \\( \rho \\) does not decrease on the
interval. ∎

Monotonicity is what makes a rounded quantity safe to compare: rounding can
merge two values, it can never swap their order.

### R5. Symmetry

`Trunc`, `NearestTiesAway` and `NearestTiesEven` are odd functions: \\( \rho(-x)
= -\rho(x) \\). `Floor` and `Ceil` are mirror images of each other: \\( \lfloor
-x \rfloor = -\lceil x \rceil \\). `NearestTiesUp` is not symmetric: 0.5 goes to
1 but -0.5 goes to 0.

### R6. Shifting by an integer

For `Floor`, `Ceil` and `NearestTiesUp`, \\( \rho(x + n) = \rho(x) + n \\) for
every integer \\( n \\). For `NearestTiesEven` this holds for even \\( n \\).
For `Trunc` and `NearestTiesAway` it holds when \\( x \\) and \\( x + n \\) have
the same sign.

This matters when an offset is applied before or after a rounding: with `Floor`,
`Ceil` and `NearestTiesUp` the order is irrelevant.

## Choosing a mode

The library never picks a mode for the caller, because the right one depends on
what the number is for.

| Need                                                       | Mode                                 |
| ---------------------------------------------------------- | ------------------------------------ |
| Intermediate results of a computation; no systematic drift | `NearestTiesEven`                    |
| A value that must never be reported above the true one     | `Floor`                              |
| A value that must never be reported below the true one     | `Ceil`                               |
| Same behaviour as C integer division                       | `Trunc`                              |
| "Round half up" as taught at school, for positive values   | `NearestTiesAway` or `NearestTiesUp` |
| Same behaviour as legacy `(x + half) >> k` code            | `NearestTiesUp`                      |

**Bias.** Suppose the fractional parts of the inputs are spread evenly. The
directed modes shift the mean by half a step (`Floor` down, `Ceil` up, `Trunc`
towards zero). The nearest modes have no bias away from ties. On ties,
`NearestTiesUp` always moves up and `NearestTiesAway` always moves away from
zero, so a long sum of rounded values drifts; `NearestTiesEven` moves up half of
the time and down the other half, and does not drift. Ties are frequent in
practice: halving an odd raw value always produces one.
