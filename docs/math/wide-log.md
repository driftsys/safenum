# The logarithms on 64 bits

`Dec64` and `Fx64` have `checked_ln`, `checked_log2` and `checked_log10`, with
the contract of [the 32-bit logarithms](log.md): faithful, with a stated bound.
This page states the bound, derives it, gives the measured worst case and the
tests that enforce it.

```rust
use safenum::{Dec64, Fx64, Rounding};

let x: Dec64<15> = "10".parse().unwrap();
// ln 10 = 2.3025850929940456...
assert_eq!(x.checked_ln(Rounding::Floor).unwrap().to_string(), "2.302585092994045");
assert_eq!(x.checked_ln(Rounding::Ceil).unwrap().to_string(), "2.302585092994046");

let eight = Fx64::<32>::checked_from_int(8).unwrap();
let three = Fx64::<32>::checked_from_int(3).unwrap();
assert_eq!(eight.checked_log2(Rounding::Floor), Some(three));

// Zero and the negative values have no logarithm.
assert_eq!(Dec64::<15>::ZERO.checked_ln(Rounding::Floor), None);
```

## The stated bound

Let \\( y \\) be the true result in steps of the format (a real number of either
sign), \\( r \\) the raw value returned and \\( S \\) the scale. With \\( \eta =
2^{-99} S \\), which is at most \\( 2^{-37} \\):

| Mode    | Guarantee                                                                         |
| ------- | --------------------------------------------------------------------------------- |
| nearest | \\( \lvert r - y \rvert \le \tfrac{1}{2} + \eta \\)                               |
| `Floor` | \\( r \le y \\) and \\( y - r < 1 + 2\eta \\)                                     |
| `Ceil`  | \\( r \ge y \\) and \\( r - y < 1 + 2\eta \\)                                     |
| `Trunc` | `Floor` for a positive result, `Ceil` for a negative one; never the opposite sign |

The result is `None` for zero and for a negative argument, and when the value
selected by these rules is not a raw value of the format: the values of
`Fx64<62>` lie in \\( [-2, 2) \\), so \\( \ln x \\) has no value there for \\( x
< e^{-2} \\).

The exact points are those of the 32-bit functions, returned exactly in every
mode, or as `None` when the format does not hold the integer: \\( \ln 1 = 0 \\),
\\( \log_2 2^k = k \\) and \\( \log_{10} 10^k = k \\) for every power of the
format.

The exact points of a decimal format are found without a division, which a
32-bit processor does in software. Since \\( 10^k = 2^k 5^k \\) with \\( 5^k \\)
odd, a power of ten has exactly \\( k \\) trailing zero bits: the count of
trailing zeros of the raw value gives the only possible \\( k \\), and one entry
of the table of powers confirms it. In the same way \\( a = 2^k 10^D \\) has \\(
D + k \\) trailing zeros, for \\( k \\) of either sign: the count less \\( D \\)
gives the only possible \\( k \\), and \\( a \\) shifted right by \\( k \\), or
\\( 10^D \\) shifted right by \\( -k \\), is compared with the other. Both
shifts are exact when the answer is yes, and the comparison fails otherwise.

## The method

As on 32 bits, \\( y = (\log_2 a - \log_2 S) \cdot C \\) with \\( C = S / \log_2
b \\), for the raw argument \\( a \\), \\( 0 < a < 2^{63} \\).

1. **Kernel.** \\( L = \log_2 a \\) is computed in units of \\( 2^{-120} \\).
   Write \\( a = 2^e m \\) with \\( m \in [1, 2) \\); a power of two gives \\( L
   = e \\) exactly. Otherwise \\( m \\) is brought close to one in two exact
   steps, each a multiplication by a short reciprocal rounded up:
   - the five bits after the leading one of \\( m \\) select \\( c_i = \lceil
     2^{16} / (1 + i/32) \rceil \\), and \\( m c_i / 2^{16} = 1 + r_1 \\) with
     \\( 0 \le r_1 < 1/32 + 2^{-15} \\);
   - the eleven bits after the leading one of \\( 1 + r_1 \\) select \\( d_j =
     \lceil 2^{16} / (1 + j/2048) \rceil \\), for \\( j \\) in 0 to 64, and \\(
     (1 + r_1) d_j / 2^{16} = 1 + r \\) with \\( 0 \le r < 2^{-10.95} \\).

   Both products are exact: \\( m \\) has 63 bits and the two factors 17 at
   most, 96 bits in all. Rounding the reciprocals up is what keeps \\( r_1 \\)
   and \\( r \\) from being negative. Then \\[ \log_2 m = -\log_2
   \frac{c_i}{2^{16}} - \log_2 \frac{d_j}{2^{16}} + \log_2 (1 + r). \\] The
   first two terms come from tables of 32 and 65 values, in units of \\(
   2^{-126} \\). The third is the Taylor polynomial of degree 8, \\( r (q_1 - r
   (q_2 - r (q_3 - \dots))) \\) with \\( q_n = 1 / (n \ln 2) \\): every
   coefficient is used as a positive number, since \\( r \ge 0 \\). The terms of
   degree 5 to 8 are below \\( 2^{-54} \\) together and their factor is
   evaluated on 64 bits; the terms of degree 4 to 1 on 128 bits.
2. **Offset.** \\( \log_2 S \\) is subtracted: the integer \\( F \\) in binary,
   \\( D \log_2 10 \\) from a table rounded to \\( 2^{-120} \\) in decimal. The
   difference is kept as a sign and a magnitude below \\( 2^{127} \\).
3. **Scaling and rounding.** The constant \\( C \\) is stored as a 128-bit
   integer \\( M \\) and a shift \\( h \\), with \\( 2^{127} \le M < 2^{128}
   \\). The magnitude is multiplied by \\( M \\) and the high 128 bits of the
   product are kept: \\( w \\), with \\( y = w / 2^{h - 8} \\). This last shift
   is the only rounding, as on 32 bits: a nearest mode rounds \\( w \\), `Floor`
   rounds \\( w - E \\) down and `Ceil` rounds \\( w + E \\) up, and `Trunc`
   returns zero when the interval between the two contains zero.

The 128-bit products are those of [the exponentials](wide-exp.md): three 64-bit
by 64-bit products, short of the true high half by 2 at most.

## The derivation

**Kernel: below \\( 2^{19} \\) units of \\( 2^{-120} \\).**

- The polynomial stops at degree 8. The series alternates with decreasing terms,
  so the error is below the first neglected term, \\( r^9 / (9 \ln 2) \\). With
  \\( r < 2^{-10.95} \\) that is below \\( 2^{-101.2} \\), or \\( 2^{18.8} \\)
  units.
- The factor of degree 5 to 8, in units of \\( 2^{-62} \\): four coefficients
  rounded, three products truncated, \\( r \\) replaced by its high 64 bits;
  below 6 units. It is multiplied by \\( r^5 < 2^{-54.7} \\) in the result:
  below \\( 2^{-114} \\), or \\( 2^{6} \\) units.
- The terms of degree 4 to 1, the last product and the two table values: below
  \\( 20 \cdot 2^{-126} \\), less than one unit.
- The result is truncated to \\( 2^{-120} \\): less than one unit.

The sum is below \\( 2^{18.8} + 2^6 + 2 < 2^{19} \\). The truncation of the
series sets the bound, and the measured worst case is at it.

**Offset: at most 0.5 unit**, in decimal only.

**Product by the constant: below 4 units.** The high half is short by less than
3; \\( M / 2^h \\) is within a relative \\( 2^{-128} \\) of \\( C \\), which is
less than half a unit on a product below \\( 2^{127} \\). And \\( M / 2^{128} <
1 \\): the error of the difference is not enlarged.

**Total.** The value handed to the final rounding is within \\( 2^{19} + 5 \\)
of the true one, in its own units. The code uses \\( E = 2^{20} \\).

**In steps of the format.** A unit of \\( w \\) is \\( 2^{8 - h} \\) of a step,
and \\( 2^{-h} \le C / 2^{127} \\), so

\\[ \eta = 2^{20} \cdot 2^{8 - h} \le 2^{-99} C \le 2^{-99} S \le 2^{-37}, \\]

since \\( C \le S \\) for the three bases and \\( S \le 2^{62} \\). The bound is
the same for every argument of a format.

## Directed modes near a representable value

A directed mode may return the next value outward when the true result lies
within \\( 2\eta \\) of a representable value, and a nearest mode either
neighbour within \\( \eta \\) of a midpoint. By chance this concerns about one
argument in \\( 2^{37} \\) in the finest formats, and far fewer in the others.

It happens systematically beside one: \\( \ln (1 + k/S) \cdot S = k - k^2 / (2S)

- \dots \\) is below the raw value \\( k \\) by less than the allowance for the
  smallest \\( k \\). `Ceil` of `checked_ln` then returns \\( k + 1 \\), on both
  sides of one, and so does `Trunc` below one. Measured on the library, this
  concerns the first \\( 2^{F - 49.5} \\) raw steps above one in `Fx64<F>` for
  \\( F \ge 50 \\) (5 792 in `Fx64<62>`, one in `Fx64<50>`), and the first 1
  348, 106, 11 and 1 in `Dec64<18>`, `Dec64<17>`, `Dec64<16>` and `Dec64<15>`.
  `Floor` is not affected beside one.

## Measured worst case

Against a reference computed with 256 fractional bits, on the samples of the
unit tests:

| Quantity                                | Derived bound            | Measured worst case     | Sample                                                                            |
| --------------------------------------- | ------------------------ | ----------------------- | --------------------------------------------------------------------------------- |
| Kernel \\( \log_2 a \\)                 | \\( 2^{19} \\) units     | \\( 2^{18.75} \\) units | every integer up to 4096, the ends of the intervals of both tables, 20 000 random |
| Value before rounding, offset and scale | \\( 2^{19} + 5 \\) units | \\( 2^{18.61} \\) units | 19 800 arguments: every decimal scale, three binary ones, the three bases         |

A unit of the first line is \\( 2^{-120} \\) of the base-2 logarithm. An error
of \\( 2^{18.75} \\) units is \\( 2^{-39.25} \\) of a step in the finest format.

## Cost

Three 64-bit by 64-bit products for the two exact steps, three narrow and five
128-bit products in the kernel (fifteen 64-bit by 64-bit products), one 128-bit
product by the constant, and shifts. There is no loop that depends on the
argument and no division in the kernel. The decimal `checked_log2` divides the
raw argument by the scale, or the scale by it (64-bit divisions), to detect a
power of two. The constants are tables of 32 and 65 short reciprocals and of
their logarithms on 128 bits, 8 coefficients, four tables of 19 constants and
the powers of ten: about 3.5 kilobytes. The figures are in
[What an operation costs](../guide/cost.md).

Monotonicity is not claimed for these functions.

## Checked by

- Unit tests in `src/log64.rs`: every constant is recomputed by the reference
  (`tables_are_the_documented_values`,
  `reduction_constants_are_the_documented_values`); the two measurements above
  are asserted against their derived bounds
  (`kernel_is_within_its_derived_bound`,
  `wide_value_is_within_its_derived_bound`); `rounding_follows_the_mode` (one
  column per mode, both signs), `directed_modes_round_the_interval` and
  `results_outside_i64_are_none` check the final rounding one unit either side
  of every decision; `exact_points` covers every exact point of every format;
  `power_of_ten_is_the_logarithm` and `power_of_two_times_is_the_exact_division`
  compare the two tests of an exact point with the divisions they replace;
  `ln_beside_one_steps_outward_in_the_finest_formats` pins the behaviour beside
  one.
- Unit tests `log_known_values` and `log_exact_points_and_ends` (`src/fx64.rs`,
  `src/dec64.rs`): values from an independent high-precision computation, both
  ends of the range, results that do not fit.
- Oracle tests `log64_*`: random arguments and modes in six formats of each
  type, checked against the table of the stated bound.
- Grid test `grid_log64`: every `F` and every `D`, the three bases, every mode;
  the neighbours of every power of two and of ten; the exact points; the six
  results of one argument checked against each other.
- Exhaustive test `log64_small_arguments`: every raw value up to 6 000, in four
  small formats.
- Kani harnesses `log64_exact_points`, `log64_of_non_positive_is_none`,
  `log64_kernel_total` and `log64_round_total`. The value for an argument that
  is not an exact point is not proved: see
  [Proofs and their limits](../guide/proofs.md).
