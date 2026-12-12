# The exponentials on 64 bits

`Dec64` and `Fx64` have `checked_exp`, `checked_exp2` and `checked_exp10`, with
the contract of [the 32-bit exponentials](exp.md): faithful, with a stated
bound. The method is the same on integers twice as wide. This page states the
bound, derives it, gives the measured worst case and the tests that enforce it.

```rust
use safenum::{Dec64, Fx64, Rounding};

let one = Dec64::<15>::ONE;
// e = 2.718281828459045235...
assert_eq!(one.checked_exp(Rounding::Floor).unwrap().to_string(), "2.718281828459045");
assert_eq!(one.checked_exp(Rounding::Ceil).unwrap().to_string(), "2.718281828459046");

let three = Fx64::<32>::checked_from_int(3).unwrap();
let eight = Fx64::<32>::checked_from_int(8).unwrap();
assert_eq!(three.checked_exp2(Rounding::Floor), Some(eight));
```

## The stated bound

Let \\( y \\) be the true result in steps of the format, and \\( r \\) the raw
value returned. With \\( \eta = 2^{-34} \\):

| Mode             | Guarantee                                           |
| ---------------- | --------------------------------------------------- |
| nearest          | \\( \lvert r - y \rvert \le \tfrac{1}{2} + \eta \\) |
| `Floor`, `Trunc` | \\( r \le y \\) and \\( y - r < 1 + 2\eta \\)       |
| `Ceil`           | \\( r \ge y \\) and \\( r - y < 1 + 2\eta \\)       |

More precisely \\( \eta \\) is the smaller of \\( 2^{-34} \\) and \\( 2^{-97} y
\\): the approximation has a relative error, and \\( 2^{-34} \\) is its value
for the largest results. The result is `None` when the value selected by these
rules is above the largest raw value, and for no other reason: a very negative
argument gives zero, or one step under `Ceil`.

The exact points are those of the 32-bit functions: \\( e^0 = 1 \\); \\( 2^n \\)
for an integer \\( n \\), rounded once from the exact power; \\( 10^n \\) for an
integer \\( n \\) whenever the format holds it (\\( n \ge 0 \\) in binary, \\( n
\ge -D \\) in decimal).

## The method

As on 32 bits, every case is brought to a power of two: \\( y = 2^{t} S \\) with
\\( t = a c \\) and \\( c = \log_2 b / S \\), for the raw argument \\( a \\),
the base \\( b \\) and the scale \\( S \\).

1. **Reduction.** The constant \\( c \\) is stored as a 128-bit integer \\( M
   \\) and a shift \\( h \\), with \\( 2^{127} \le M < 2^{128} \\) and \\( M /
   2^h \\) the rounding of \\( c \\) to 128 significant bits. The product \\(
   \lvert a \rvert M \\) is formed exactly on 192 bits and split at bit \\( h
   \\) into an integer \\( k \\) and a fraction \\( f \in [0, 1) \\) truncated
   to 128 bits. For a negative argument, \\( -(k + f) = -(k + 1) + (1 - f) \\),
   and \\( 1 - f \\) is taken as the complement of the 128 bits of \\( f \\),
   which is short by one unit of \\( 2^{-128} \\) at most.
2. **Kernel.** \\( 2^f \\) is computed as an integer \\( m \\) in units of \\( u
   = 2^{-126} \\). The five leading bits of \\( f \\) select \\( T_i = 2^{i/32}
   \\) in a table of 32 values of 128 bits. The rest, \\( \rho < 1/32 \\), goes
   through the Taylor polynomial of degree 12 of \\( 2^\rho - 1 \\), written in
   \\( z = 32 \rho \in [0, 1) \\) and evaluated by Horner's rule. The terms of
   degree 6 to 12 are below \\( 2^{-42} \\) together: their factor is evaluated
   on 64 bits, in units of \\( 2^{-104} \\), with the high 64 bits of \\( z \\).
   The terms of degree 5 to 1 are evaluated on 128 bits. Then \\( m = T_i + T_i
   p \\).
3. **Scaling and rounding.** Let \\( 2^d \\) be the power of two just above the
   scale (\\( 2^{d-1} \le S < 2^d \\)). The value \\( w = \lfloor m S / 2^d
   \rfloor \\) is formed from two 64-bit by 64-bit products; it lies in \\(
   [2^{125}, 2^{128}) \\), and \\( y = w / 2^{126 - d - k} \\). This last shift
   is the only rounding. A nearest mode rounds \\( w \\); `Floor` rounds \\( w -
   E \\) down and `Ceil` rounds \\( w + E \\) up, where \\( E \\) bounds the
   error of \\( w \\).

A 128-bit product keeps the high half of a 256-bit one. It is built from three
64-bit by 64-bit products, not four: the product of the two low halves is left
out. The result is the true high half less 0, 1 or 2, since what is dropped (two
truncated cross products and the low one) is below \\( 3 \cdot 2^{128} \\).

Two early exits bound the work: \\( k \ge 64 \\) is out of range in every mode,
and \\( k \le -130 \\) is a value under half a step. For \\( 2^x \\) in binary
the reduction is exact. The exact points are detected before the reduction and
take a path with \\( E = 0 \\), on which \\( m = 2^{126} \\) and \\( w \\) is
exact.

In a decimal format an integer argument is a multiple of \\( 10^D \\), which has
at least \\( D \\) trailing zero bits. A raw value with fewer is refused without
a division, which a 32-bit processor does in software; for the others one
division gives the quotient and its product with \\( 10^D \\) confirms it.

## The derivation

Errors are counted in units \\( u = 2^{-126} \\) of the mantissa \\( m \\).

**Kernel: below \\( 2^{27} \\) units.**

- The polynomial stops at degree 12. The neglected terms sum to less than \\(
  (\ln 2 / 32)^{13} / 13! \cdot 1.01 < 2^{-104} \\).
- The factor of degree 6 to 12, in units of \\( 2^{-104} \\): seven coefficients
  rounded (at most one half each), seven products truncated (below one each),
  and \\( z \\) replaced by its high 64 bits, which lowers each product by less
  than \\( 2^{-64} \\) of a value below \\( 2^{62} \\), that is by less than a
  quarter. Each of these errors is then multiplied by factors below one. The
  factor is within \\( 7 \cdot 1.75 = 12.25 \\) units of \\( 2^{-104} \\).
- The terms of degree 5 to 1: five coefficients rounded to \\( 2^{-128} \\) and
  six products short by less than three units of \\( 2^{-128} \\) each, less
  than \\( 2^{-123} \\) together.

So the polynomial value \\( p \\) is within \\( 13.3 \cdot 2^{-104} \\) of \\(
2^\rho - 1 \\). The table value is within \\( u/2 \\) and is multiplied by \\( 1

- p < 1.03 \\). The error of \\( p \\) is multiplied by \\( T_i < 2 \\): at most
  \\( 26.6 \cdot 2^{-104} = 26.6 \cdot 2^{22} u < 2^{26.8} u \\). The last
  product is short by less than \\( 3 u \\). The sum is below \\( 2^{27} \\)
  units.

The 64-bit factor sets this bound. It is what makes the kernel cost seven narrow
products and six wide ones, and not thirteen wide ones; the bound that results
is still far below what the result needs.

**Reduced argument: at most 47 units.** The constant is within \\( 2^{-h-1} \\)
of \\( c \\), so \\( \lvert \hat{t} - t \rvert \le \lvert \hat{t} \rvert / (2M)
\le \lvert \hat{t} \rvert \cdot 2^{-128} \\), and between the two early exits
\\( \lvert \hat{t} \rvert < 130 \\). The fraction is truncated to 128 bits and,
for a negative argument, short by one more unit. So the exponent is within \\(
\delta = 132 \cdot 2^{-128} \\) of the true one, which moves a mantissa below 2
by less than \\( 2 \ln 2 \cdot \delta \cdot 1.01 < 46.3 u \\).

**Scaling.** \\( w \\) is \\( m S / 2^d \\) truncated, and \\( S / 2^d < 1 \\):
the error of \\( m \\) is not enlarged, and the truncation adds less than one.
The value handed to the final rounding is within \\( 2^{27} + 48 \\) of the true
one, in its own units. The code uses \\( E = 2^{28} \\), twice the derived
bound.

**In steps of the format.** \\( w \ge 2^{125} \\), so \\( E \\) is a relative
error of at most \\( 2^{-97} \\) on the result, and a result that fits is below
\\( 2^{63} \\) steps:

\\[ \eta \le 2^{-97} \cdot 2^{63} = 2^{-34}. \\]

## Directed modes near a representable value

As on 32 bits, a directed mode may return the next value outward when the true
result lies within \\( 2\eta \\) of a representable value, and a nearest mode
either neighbour within \\( \eta \\) of a midpoint. With an allowance of \\(
2^{-97} y \\) at most on each side, about one argument in \\( 2^{34} \\) is
concerned for the largest results, by chance.

It happens systematically beside zero in the finest formats: \\( e^{k/S} S = S +
k + k^2 / (2S) + \dots \\) exceeds the raw value \\( S + k \\) by less than the
allowance for the smallest \\( k \\). `Floor` and `Trunc` of `checked_exp` then
return \\( S + k - 1 \\). Measured on the library, this concerns the first \\(
2^{F - 48} \\) raw steps above zero in `Fx64<F>` for \\( F \ge 48 \\) (16 384 in
`Fx64<62>`, one in `Fx64<48>`), and the first 2 697, 301, 33 and 2 in
`Dec64<18>`, `Dec64<17>`, `Dec64<16>` and `Dec64<15>`; somewhat fewer below
zero. `Ceil` is not affected beside zero.

## Measured worst case

Against a reference computed with 256 fractional bits, on the samples of the
unit tests:

| Quantity                     | Derived bound             | Measured worst case    | Sample                                                             |
| ---------------------------- | ------------------------- | ---------------------- | ------------------------------------------------------------------ |
| Kernel \\( 2^f \\)           | \\( 2^{27} \\) units      | \\( 2^{25.5} \\) units | 20 000 random fractions, the ends of the 32 table intervals        |
| Mantissa, reduction included | \\( 2^{27} + 47 \\) units | \\( 2^{25.5} \\) units | 43 000 arguments: every format, every base with a rounded constant |

A unit is \\( 2^{-126} \\) of a mantissa in \\( [1, 2) \\): the measured worst
case is a relative error of \\( 2^{-100.5} \\), or \\( 2^{-37.5} \\) of a step
for the largest results.

## Cost

One 64-bit by 128-bit product for the reduction; in the kernel, seven 64-bit by
64-bit high products and six 128-bit ones (eighteen 64-bit by 64-bit products);
two products by the scale, and shifts. Each 64-bit by 64-bit product is four
32-bit by 32-bit multiplications. There is no loop that depends on the argument
and no division in the kernel. The decimal `checked_exp2` and `checked_exp10`
first divide the raw argument by the scale (one 64-bit division with remainder),
to detect an integer argument. The constants are a table of 32 values of 128
bits, 12 coefficients, three tables of 19 reduction constants and the powers of
ten: about 2.1 kilobytes. The figures are in
[What an operation costs](../guide/cost.md).

Monotonicity is not claimed for these functions.

## Checked by

- Unit tests in `src/exp64.rs`: every constant is recomputed from series by the
  reference (`table_is_two_to_the_i_over_32`, `polynomial_is_the_taylor_series`,
  `reduction_constants_are_rounded_to_nearest`); the two measurements above are
  asserted against their derived bounds (`kernel_error_is_within_its_bound`,
  `mantissa_error_is_within_its_bound`); `reduce_splits_the_product` and
  `round_table` check the reduction and the final rounding, one column per mode.
- Unit test `mul_high_is_the_high_half_less_at_most_two` in `src/wide.rs`.
- Unit tests `exp_known_values` and `exp_exact_points_and_ends` (`src/fx64.rs`,
  `src/dec64.rs`): values from an independent high-precision computation, the
  exact points, both ends of the range, the behaviour beside zero.
- Unit test `whole_is_the_exact_division` (`src/exp64.rs`): the test for an
  integer argument against the remainder and the quotient it replaces.
- Oracle tests `exp64_*`: random arguments and modes in six formats of each
  type, checked against the table of the stated bound.
- Grid test `grid_exp64`: every `F` and every `D`, the three bases, every mode;
  the exact points; the six results of one argument checked against each other.
  `wide_checker_rejects_what_the_contract_forbids` tests the checker itself.
- Exhaustive test `exp64_small_formats`: every argument of a window around zero
  in four small formats.
- Kani harnesses `exp64_exact_points`, `exp64_reduce_total`,
  `exp64_kernel_total` and `exp64_round_total`. The value for a fractional
  argument is not proved: see [Proofs and their limits](../guide/proofs.md).
