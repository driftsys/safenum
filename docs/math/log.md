# The logarithms

`checked_ln`, `checked_log2` and `checked_log10` compute \\( \ln x \\), \\(
\log_2 x \\) and \\( \log_{10} x \\) on both types. They are faithful functions
of the [precision contract](functions.md), and this page follows its four parts:
the stated bound, its derivation, the measured worst case, and the tests that
enforce it.

```rust
use safenum::{Dec32, Fx32, Rounding};

let x: Dec32<4> = "10".parse().unwrap();
// ln 10 = 2.302585...
assert_eq!(x.checked_ln(Rounding::Floor).unwrap().to_string(), "2.3025");
assert_eq!(x.checked_ln(Rounding::Ceil).unwrap().to_string(), "2.3026");

let eight = Fx32::<16>::checked_from_int(8).unwrap();
let three = Fx32::<16>::checked_from_int(3).unwrap();
assert_eq!(eight.checked_log2(Rounding::Floor), Some(three));

// Zero and the negative values have no logarithm.
assert_eq!(Dec32::<4>::ZERO.checked_ln(Rounding::Floor), None);
```

## The stated bound

Let \\( y \\) be the true result in steps of the format (the true raw value, a
real number of either sign), and \\( r \\) the raw value returned. Let \\( S \\)
be the scale of the format, \\( 2^F \\) or \\( 10^D \\). With \\( \eta = 2^{-56}
S \\), which is at most \\( 2^{-26} \\):

| Mode    | Guarantee                                                                         |
| ------- | --------------------------------------------------------------------------------- |
| nearest | \\( \lvert r - y \rvert \le \tfrac{1}{2} + \eta \\)                               |
| `Floor` | \\( r \le y \\) and \\( y - r < 1 + 2\eta \\)                                     |
| `Ceil`  | \\( r \ge y \\) and \\( r - y < 1 + 2\eta \\)                                     |
| `Trunc` | `Floor` for a positive result, `Ceil` for a negative one; never the opposite sign |

The result is `None` for zero and for a negative argument, and when the value
selected by these rules is not a raw value of the format. The second case is
real in the fine formats: the values of `Fx32<30>` lie in \\( [-2, 2) \\), so
\\( \ln x \\) has no value there for \\( x < e^{-2} \\).

**Exact points.** These are returned exactly in every mode, or as `None` when
the integer is not a value of the format (\\( \log_2 2^{-30} = -30 \\) in
`Fx32<30>`):

- \\( \ln 1 = 0 \\);
- \\( \log_2 2^k = k \\) for every power of two of the format: \\( k \ge -F \\)
  in binary, \\( k \ge -D \\) in decimal;
- \\( \log_{10} 10^k = k \\) for every power of ten of the format: \\( k \ge 0
  \\) in binary, \\( k \ge -D \\) in decimal.

No other argument has a representable result. \\( \ln x \\) is irrational for a
rational \\( x \ne 1 \\). \\( \log_2 x \\) is rational only when \\( x \\) is a
rational power of two, and a rational number is such a power only for an integer
exponent; the same holds for \\( \log_{10} \\).

## The method

Every case is brought to the base-2 logarithm of the raw integer. Let \\( a \\)
be the raw argument, \\( 0 < a < 2^{31} \\), and \\( b \\) the base. Then

\\[ y = \log_b \frac{a}{S} \cdot S = (\log_2 a - \log_2 S) \cdot C, \qquad C =
\frac{S}{\log_2 b}. \\]

1. **Kernel.** \\( L = \log_2 a \\) is computed in units of \\( 2^{-59} \\).
   Write \\( a = 2^e m \\) with \\( m \in [1, 2) \\). A power of two gives \\( L
   = e \\) exactly. Otherwise the five bits after the leading one of \\( m \\)
   select an interval \\( i \\) of width \\( 1/32 \\), and \\( m \\) is
   multiplied by a 32-bit approximation \\( c_i \\) of the reciprocal of the
   centre of that interval. The product is exact (63 bits) and equals \\( 1 + r
   \\) with \\( \lvert r \rvert < 1/64 \\). Then \\[ \log_2 m = -\log_2 c_i +
   \log_2 (1 + r). \\] The first term comes from a table of 32 values. The
   second is the Taylor polynomial of degree 10, evaluated by Horner's rule.
2. **Offset.** \\( \log_2 S \\) is subtracted. In binary it is the integer \\( F
   \\). In decimal it is \\( D \log_2 10 \\), from a table rounded to \\(
   2^{-59} \\). The difference is kept as a sign and a magnitude.
3. **Scaling and rounding.** The constant \\( C \\) is stored as a 64-bit
   integer \\( M \\) and a shift \\( h \\), with \\( 2^{63} \le M < 2^{64} \\)
   and \\( M / 2^h \\) the rounding of \\( C \\) to 64 significant bits. The
   product of the magnitude by \\( M \\) is formed exactly on 128 bits. The
   final shift is the only rounding. A nearest mode rounds the product. `Floor`
   rounds the product minus \\( E M \\) down, and `Ceil` rounds the product plus
   \\( E M \\) up, where \\( E \\) bounds the error of the difference: this is
   what keeps a directed result on the correct side. `Trunc` returns zero when
   the interval between these two ends contains zero.

The exact points are detected before the kernel and returned without rounding.

## The derivation

Errors are first counted in units \\( u = 2^{-62} \\) of \\( \log_2 m \\).

**Kernel: below 1.25 units of \\( 2^{-59} \\).**

- The polynomial stops at degree 10. The neglected terms sum to less than \\(
  \lvert r \rvert^{11} / (11 \ln 2) \cdot 1.02 < 0.01 u \\).
- Each coefficient is rounded to \\( u \\) (error at most \\( u/2 \\)), and each
  Horner step truncates a product (error below \\( u \\)). Every one of these
  errors is then multiplied by \\( \lvert r \rvert < 1/64 \\) at each later
  step, so the value multiplied last by \\( r \\) is within \\( 1.5 / (1 - 1/64)
  < 1.53 u \\), which contributes less than \\( 0.03 u \\).
- The last product is truncated (below \\( u \\)), and the table value is
  rounded (at most \\( u/2 \\)).

The sum is below \\( 1.54 u \\), that is \\( 0.2 \\) units of \\( 2^{-59} \\).
The result is then truncated to \\( 2^{-59} \\), which adds less than one unit
(at most 7/8).

**Offset: at most 0.5 unit**, in decimal only.

**Constant: below 1 unit.** \\( M / 2^h \\) is within a relative \\( 2^{-64} \\)
of \\( C \\). The difference \\( \log_2 a - \log_2 S \\) is below 31 in
magnitude, that is \\( 2^{64} \\) units of \\( 2^{-59} \\).

**Total.** The value handed to the final rounding is within \\( 2.75 \\) units
of the true one, a unit being \\( 2^{-59} C \\) of a step. The code uses \\( E =
5 \\) units.

**In steps of the format.** \\( C \le S \\) for the three bases, so

\\[ \eta = 5 \cdot 2^{-59} \cdot S < 2^{-56} S \le 2^{-26}, \\]

the last step because \\( S \le 2^{30} \\) (and \\( 10^9 < 2^{30} \\)). Unlike
the exponentials, the bound does not depend on the size of the result: it is the
same for every argument of a format.

## Directed modes near a representable value

The contract allows a directed mode to return the next value outward when the
true result lies within \\( 2\eta \\) of a representable value. A nearest mode
has the same freedom within \\( \eta \\) of a midpoint (an example is below).
For the logarithms this happens in two ways.

**By chance, in the finest formats.** The allowance on each side of a
representable value is \\( 5 \cdot 2^{-59} C \\) steps: \\( 9.3 \cdot 10^{-9}
\\) for `checked_log2` in `Fx32<30>`, and \\( 2^{14} \\) times less in
`Fx32<16>`. In `Fx32<30>`, \\( \log_2 x \\) for the raw argument 1 253 500 795
is 239 783 477.000 000 001 0 steps: `Floor` returns 239 783 476, a correct lower
bound one step below the best one. For the raw argument 1 004 547 412 it is -103
188 187.999 999 998 2 steps, and `Floor` returns -103 188 189. A one-off search
over the two billion arguments of `Fx32<30>` above \\( 2^{27} \\) (not repeated
by the test suite) found 30 arguments whose true result is that close to a
representable value; 21 of them make `Floor` or `Ceil` step outward, and 3 have
no representable result at all.

**Systematically, beside one.** In `Fx32<30>`, the argument one raw step above
one gives

\\[ \ln (1 + 2^{-30}) \cdot 2^{30} = 1 - 2^{-31} + \dots \\]

The true result is below the raw value 1 by \\( 2^{-31} \\) only, less than the
allowance. `Ceil` returns 2, not 1. In general \\( \ln (1 + k/S) \cdot S = k -
k^2 / (2S) + \dots \\) This concerns `checked_ln` only, with `Ceil` on both
sides of one and with `Trunc` below one, for:

| Format     | Raw steps from one |
| ---------- | ------------------ |
| `Fx32<30>` | 1, 2, 3            |
| `Fx32<29>` | 1                  |
| `Dec32<9>` | 1, 2, 3            |

`Floor` is not affected beside one, since the true value is just below a
representable one, not just above.

## Measured worst case

Against a reference computed with 256 fractional bits, on the samples of the
unit tests (another sample can give a slightly different worst case, within the
derived bound):

| Quantity                                | Derived bound | Measured worst case | Sample                                                                         |
| --------------------------------------- | ------------- | ------------------- | ------------------------------------------------------------------------------ |
| Kernel \\( \log_2 a \\)                 | 1.25 units    | 1.06 units          | every integer up to 4096, the ends of the 32 table intervals, 20 000 random    |
| Value before rounding, offset and scale | 2.75 units    | 1.79 units          | 12 000 arguments: every decimal scale, the three bases, small and large values |

A unit is \\( 2^{-59} \\) of the base-2 logarithm. An error of 1.79 units is \\(
2^{-28.2} \\) of a step in the finest format. Both samples include the worst
argument of a one-off scan of all \\( 2^{31} - 1 \\) raw values (every format
and base for the second line), so these are the true maxima: 1.06 at the raw
value 1 963 066 029, and 1.79 for `checked_log10` in `Dec32<2>` at 1 977 465
101.

In the finest formats a nearest mode is therefore not always the correctly
rounded one: when the true result is within about one unit of a tie, the other
neighbour may be returned. In `Fx32<30>`, \\( \ln x \\) for the raw argument 1
798 367 124 is 553 760 355.500 000 000 6 steps, and the nearest modes return 553
760 355. The error is \\( \tfrac{1}{2} + 6 \cdot 10^{-10} \\), inside the bound.

## Cost

One 32-bit by 32-bit product for the reduction, eleven 64-bit by 64-bit products
in the kernel, two products by the constant (the value and its allowance), and
shifts. Each wide product is four 32-bit by 32-bit multiplications. There is no
loop that depends on the argument and no division in the kernel. The decimal
`checked_log2` divides the raw argument by the scale once (a 32-bit division),
to detect a power of two. The constants are two tables of 32 values, 10
coefficients, four tables of 10 constants and the powers of ten: about 1
kilobyte.

Monotonicity is not claimed for these functions.

## Checked by

- Unit tests in `src/log.rs`: every constant is recomputed by the reference
  (`tables_are_the_documented_values`,
  `reduction_constants_are_the_documented_values`); the two measurements above
  are asserted against their derived bounds
  (`kernel_is_within_its_derived_bound`,
  `wide_value_is_within_its_derived_bound`); `rounding_follows_the_mode`,
  `directed_modes_round_the_interval` and `results_outside_i32_are_none` check
  the final rounding for both signs, one unit either side of every decision;
  `exact_points` covers every exact point of every format;
  `ln_beside_one_steps_outward_in_the_finest_formats` pins the table above.
- Unit tests `log_known_values` (`src/fx.rs`, `src/dec.rs`): values from an
  independent high-precision computation, both ends of the range, results that
  do not fit; `log2_directed_modes_step_outward_by_chance` pins the two examples
  above.
- Oracle tests `log_*`: random arguments and modes in six formats of each type,
  checked against the table of the stated bound.
- Grid test `grid_log`: every `F` and every `D`, the three bases, every mode;
  the neighbours of every power of two and of ten; the exact points; the six
  results of one argument checked against each other.
  `signed_checker_rejects_what_the_contract_forbids` tests the checker itself.
- Exhaustive test `log_small_arguments`: every raw value up to 12 000, in four
  small formats.
- Kani harnesses `log_exact_points`, `log_of_non_positive_is_none`,
  `log_kernel_total_00` to `_31` and `log_round_total` (the last two together:
  no panic for any argument, in any format). The value for an argument that is
  not an exact point is not proved: see
  [Proofs and their limits](../guide/proofs.md).

The reference (`tests/common/big.rs`) shares nothing with the implementation: it
computes the logarithm of an integer from an `atanh` series on big integers, and
changes the base with a reciprocal from Newton's iteration.
