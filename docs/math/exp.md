# The exponentials

`checked_exp`, `checked_exp2` and `checked_exp10` compute \\( e^x \\), \\( 2^x
\\) and \\( 10^x \\) on both types. They are the first faithful functions of the
[precision contract](functions.md), and this page follows its four parts: the
stated bound, its derivation, the measured worst case, and the tests that
enforce it.

```rust
use safenum::{Dec32, Fx32, Rounding};

let x: Dec32<4> = "0.5".parse().unwrap();
// e^0.5 = 1.6487212...
assert_eq!(x.checked_exp(Rounding::Floor).unwrap().to_string(), "1.6487");
assert_eq!(x.checked_exp(Rounding::Ceil).unwrap().to_string(), "1.6488");

let three = Fx32::<16>::checked_from_int(3).unwrap();
let eight = Fx32::<16>::checked_from_int(8).unwrap();
assert_eq!(three.checked_exp2(Rounding::Floor), Some(eight));
```

## The stated bound

Let \\( y \\) be the true result in steps of the format (the true raw value, a
real number), and \\( r \\) the raw value returned. With \\( \eta = 2^{-25} \\):

| Mode             | Guarantee                                           |
| ---------------- | --------------------------------------------------- |
| nearest          | \\( \lvert r - y \rvert \le \tfrac{1}{2} + \eta \\) |
| `Floor`, `Trunc` | \\( r \le y \\) and \\( y - r < 1 + 2\eta \\)       |
| `Ceil`           | \\( r \ge y \\) and \\( r - y < 1 + 2\eta \\)       |

An exponential is positive, so `Trunc` is `Floor`. The result is `None` when the
value selected by these rules is above the largest raw value. There is no other
failure: a very negative argument gives zero, or one step under `Ceil`, since
the true value is positive.

**Exact points.** These are returned exactly in every mode:

- \\( e^0 = 1 \\);
- \\( 2^n \\) for an integer \\( n \\). More than that: for an integer argument
  `checked_exp2` rounds the exact power once, so it is correctly rounded even
  when the power is not representable (\\( 2^{-4} = 0.0625 \\) in `Dec32<3>`);
- \\( 10^n \\) for an integer \\( n \\) whenever the power is representable: \\(
  n \ge 0 \\) in binary, \\( n \ge -D \\) in decimal.

No other argument has a representable result: \\( e^x \\) is irrational for a
rational \\( x \ne 0 \\), and \\( 2^x \\) and \\( 10^x \\) are irrational for a
rational \\( x \\) that is not an integer.

## The method

Every case is brought to a power of two. Let \\( S \\) be the scale of the
format (\\( 2^F \\) or \\( 10^D \\)), \\( a \\) the raw argument and \\( b \\)
the base. Then

\\[ y = b^{a/S} \cdot S = 2^{t} \cdot S, \qquad t = a \cdot c, \qquad c =
\frac{\log_2 b}{S}. \\]

1. **Reduction.** The constant \\( c \\) is stored as a 64-bit integer \\( M \\)
   and a shift \\( h \\), with \\( 2^{63} \le M < 2^{64} \\) and \\( M / 2^h \\)
   the rounding of \\( c \\) to 64 significant bits. The product \\( a M \\) is
   formed exactly on 96 bits, and split at bit \\( h \\) into an integer \\( k
   \\) and a fraction \\( f \in [0, 1) \\) kept on 64 bits: \\( \hat{t} = k + f
   \\).
2. **Kernel.** \\( 2^f \\) is computed in \\( [1, 2) \\) as an integer \\( m \\)
   in units of \\( 2^{-62} \\). The five leading bits of \\( f \\) select \\(
   2^{i/32} \\) in a table of 32 values. The rest, \\( \rho < 1/32 \\), goes
   through the Taylor polynomial of degree 8 of \\( 2^{\rho} - 1 \\), evaluated
   by Horner's rule. Then \\( m = T_i + T_i \cdot p \\).
3. **Scaling and rounding.** The product \\( m S \\) is exact (under 95 bits),
   and \\( y = m S / 2^{62 - k} \\). The final shift is the only rounding: it
   reads the first bit it drops, which is the half step, and whether a lower bit
   is set; these two facts and the parity of the quotient decide every mode, and
   no remainder is computed. A nearest mode rounds \\( m S \\). `Floor` rounds
   \\( m S - E S \\) down and `Ceil` rounds \\( m S + E S \\) up, where \\( E
   \\) bounds the error of \\( m \\): this is what keeps a directed result on
   the correct side.

For \\( 2^x \\) in binary the reduction is exact: \\( k \\) and \\( f \\) are
the integer and fraction bits of the argument. The exact points are detected
before the reduction (zero, or an integer argument) and take a path with \\( E =
0 \\).

Two early exits bound the work: \\( k \ge 32 \\) is out of range in every mode,
and \\( k \le -65 \\) is a value under half a step.

## The derivation

Errors are counted in units \\( u = 2^{-62} \\) of the mantissa \\( m \\), whose
true value is \\( 2^{t - k} \cdot 2^{62} \\).

**Kernel: at most 8 units.**

- The polynomial stops at degree 8. The neglected terms sum to less than \\(
  (\ln 2 / 32)^9 / 9! \cdot 1.01 < 2^{-68} \\).
- Each of the 8 coefficients is rounded to \\( 2^{-64} \\) (error at most half
  of that), and each of the 8 Horner steps truncates a product (error below \\(
  2^{-64} \\)). Every one of these errors is then multiplied by factors below
  one. The polynomial value \\( p \\) is therefore within \\( 12.1 \cdot 2^{-64}
  \\) of \\( 2^{\rho} - 1 \\).
- The table value is within \\( u/2 \\); multiplied by \\( 1 + p < 1.03 \\) it
  contributes at most \\( 0.52 u \\). The error of \\( p \\) is multiplied by
  \\( T_i < 2 \\), which gives at most \\( 6.1 u \\). The last product is
  truncated, at most \\( u \\).

The sum is below \\( 0.52 + 6.1 + 1 < 8 \\) units.

**Reduced argument: at most 24 units.**

- The constant is within \\( 2^{-h-1} \\) of \\( c \\), so \\( \lvert \hat{t} -
  t \rvert \le \lvert a \rvert / 2^{h+1} = \lvert \hat{t} \rvert / (2M) \le
  \lvert \hat{t} \rvert \cdot 2^{-64} \\). Between the two early exits, \\(
  \lvert \hat{t} \rvert < 65 \\).
- The fraction is truncated to 64 bits: less than \\( 2^{-64} \\).

So the exponent is within \\( \delta = 66 \cdot 2^{-64} \\) of the true one. An
error \\( \delta \\) on the exponent multiplies the result by \\( 2^{\delta}
\\), which moves a mantissa below 2 by less than \\( 2 \ln 2 \cdot \delta \cdot
1.01 < 23.2 u \\).

**Total.** The mantissa is within \\( 32 u \\) of the true one. The code uses
\\( E = 64 u \\), twice the derived bound.

**In steps of the format.** The result is \\( m S / 2^{62-k} \\) with \\( m \ge
2^{62} \\), so an error of \\( E \\) on \\( m \\) is a relative error of at most
\\( 64 \cdot 2^{-62} = 2^{-56} \\) on the result. A result that fits is below
\\( 2^{31} \\) steps:

\\[ \eta \le 2^{-56} \cdot 2^{31} = 2^{-25}. \\]

The bound is reached only by the largest results. In general the approximation
is within \\( 2^{-56} y \\) steps.

## Directed modes near a representable value

The contract allows a directed mode to return the next value outward when the
true result lies within \\( 2\eta \\) of a representable value. A nearest mode
has the same freedom within \\( \eta \\) of a midpoint, where it may return
either neighbour. For the exponentials this happens in two ways.

**By chance, for large results in the finest formats.** The allowance on each
side of a representable value is \\( 2^{-56} \\) of the power of two at or below
\\( y \\), between \\( 2^{-57} y \\) and \\( 2^{-56} y \\) steps, about \\(
2^{-26} \\) when the result is near \\( 2^{30} \\) steps. Roughly one argument
in \\( 2^{25} \\) then falls inside it. In `Fx32<30>`, \\( 2^x \\) for the raw
argument 955 662 402 is 1 989 874 046.000 000 014 steps: `Floor` returns 1 989
874 045, a correct lower bound one step below the best one. In the other
direction, \\( e^x \\) for the raw argument 432 168 282 is 1 605 825 021.999 999
993 steps, and `Ceil` returns 1 605 825 023. A search over 943 million arguments
of `Fx32<30>` found 27 such cases across the three functions. The allowance
shrinks with the result, so they are rarer still for smaller results and coarser
formats.

**Systematically, beside zero.** In `Fx32<30>`, the argument of one raw step
gives

\\[ e^{2^{-30}} \cdot 2^{30} = 2^{30} + 1 + 2^{-31} + \dots \\]

The true result exceeds the raw value \\( 2^{30} + 1 \\) by \\( 2^{-31} \\)
only, less than the allowance. `Floor` returns \\( 2^{30} \\), not \\( 2^{30} +
1 \\). This concerns `checked_exp` with `Floor` or `Trunc`, for the first few
raw values on each side of zero (five at most), in the formats with \\( F \ge 28
\\) and in `Dec32<9>`: there \\( e^x \\) exceeds \\( 1 + x \\) by less than the
allowance. `Ceil` is not affected beside zero, since the true value is just
above a representable one, not just below.

## Measured worst case

Against a reference computed with 256 fractional bits, on the samples of the
unit tests (another sample can give a slightly different worst case, within the
derived bound):

| Quantity                     | Derived bound | Measured worst case | Sample                                                             |
| ---------------------------- | ------------- | ------------------- | ------------------------------------------------------------------ |
| Kernel \\( 2^f \\)           | 8 units       | 4.98 units          | 20 000 random fractions, the ends of the 32 table intervals        |
| Mantissa, reduction included | 32 units      | 18.2 units          | 37 000 arguments: every format, every base with a rounded constant |

A mantissa error of 18.2 units is \\( 2^{-26.8} \\) of a step for the largest
results.

## Cost

One 96-bit product for the reduction, nine 64-bit by 64-bit high products in the
kernel, one product by the scale, and shifts. Each wide product is four 32-bit
by 32-bit multiplications. There is no loop that depends on the argument and no
division in the kernel. The decimal `checked_exp2` and `checked_exp10` first
divide the raw argument by the scale (one 32-bit division with remainder), to
detect an integer argument. The constants are a table of 32 values, 8
coefficients, three tables of 10 reduction constants and the powers of ten:
about 800 bytes.

Monotonicity is not claimed for these functions.

## Checked by

- Unit tests in `src/exp.rs`: every constant is recomputed from series by the
  reference (`table_is_two_to_the_i_over_32`, `polynomial_is_the_taylor_series`,
  `reduction_constants_are_rounded_to_nearest`); the two measurements above are
  asserted against their derived bounds (`kernel_error_is_within_its_bound`,
  `mantissa_error_is_within_its_bound`); `reduce_splits_the_product` and
  `round_table` check the reduction and the final rounding, one column per mode.
- Unit tests in `src/wide.rs` for the two-limb arithmetic.
- Unit tests `exp_known_values` (`src/fx.rs`, `src/dec.rs`): values from an
  independent high-precision computation, the exact points, both ends of the
  range.
- Oracle tests `exp_*`: random arguments and modes in five formats of each type,
  checked against the table of the stated bound.
- Grid test `grid_exp`: every `F` and every `D`, the three bases, every mode;
  the exact points; the six results of one argument checked against each other.
- Exhaustive test `exp_whole_window`: every argument whose result is neither
  zero nor out of range, in four small formats.
- Kani harnesses `wide_matches_u128`, `wide_shr_round_spec` (the two-limb
  arithmetic), `exp_exact_points` (integer arguments) and `exp_total` (no panic
  for any 32-bit argument). The value for a fractional argument is not proved:
  see [Proofs and their limits](../guide/proofs.md).

The reference (`tests/common/big.rs`) shares nothing with the implementation: it
computes \\( \ln 2 \\) and \\( \ln 10 \\) from `atanh` series and the
exponential from its Taylor series, on big integers.
