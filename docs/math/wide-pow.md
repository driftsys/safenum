# The powers on 64 bits

`Dec64` and `Fx64` have `checked_powi`, for an integer exponent of either sign,
and `checked_pow`, for an exponent of the same format, with the contract of
[the 32-bit powers](pow.md): an exact path that rounds once, and a faithful path
with a stated bound. `checked_pow` with an exponent that is an integer is
`checked_powi`. This page states the bound, derives it, gives the measured worst
case and the tests that enforce it.

```rust
use safenum::{Dec64, Fx64, Rounding};

let x: Dec64<12> = "1.05".parse().unwrap();
// 1.05^100 = 131.501257846303455...
assert_eq!(x.checked_powi(100, Rounding::Floor).unwrap().to_string(), "131.501257846303");
assert_eq!(x.checked_powi(100, Rounding::Ceil).unwrap().to_string(), "131.501257846304");

// Exact results are exact in every mode.
let q = |i| Fx64::<32>::checked_from_int(i).unwrap();
assert_eq!(q(-3).checked_powi(3, Rounding::Floor), Some(q(-27)));
assert_eq!(q(-3).checked_powi(3, Rounding::Ceil), Some(q(-27)));

// 4^0.5 = 2, exactly; 2^0.5 = 1.41421356237309504...
let half = Fx64::<32>::from_raw(1 << 31);
assert_eq!(q(4).checked_pow(half, Rounding::Ceil), Some(q(2)));
let two: Dec64<15> = "2".parse().unwrap();
let root = two.checked_pow("0.5".parse().unwrap(), Rounding::Floor).unwrap();
assert_eq!(root.to_string(), "1.414213562373095");
```

## The stated bound

Let \\( y \\) be the true result in steps of the format, of either sign, and \\(
r \\) the raw value returned.

**Fixed cases.** \\( x^0 = 1 \\) for every \\( x \\), zero included. Zero to a
positive power is zero, and to a negative one `None`. \\( x^1 = x \\). A
negative \\( x \\) with an exponent that is not an integer gives `None`.

**Correctly rounded cases.** Write \\( x = p / q \\) in lowest terms, and let
\\( n \\) be the integer exponent. The result is the exact value rounded once,
in every mode, when one of these holds:

- \\( p^{\lvert n \rvert} \\) and \\( q^{\lvert n \rvert} \\) are below \\(
  2^{63} \\);
- \\( n = 2 \\): a square is `checked_mul` of the value by itself, over the
  whole range;
- the exact result is a value of the format, or lies halfway between two.

For an exponent \\( n / b \\) in lowest terms with \\( b > 1 \\), the result is
rational only when \\( p = s^b \\) and \\( q = t^b \\) for integers \\( s \\)
and \\( t \\). It is then \\( (s / t)^n \\), and the first and the last rule
apply to it with \\( s \\) and \\( t \\) in place of \\( p \\) and \\( q \\).

So an exact result is returned exactly, and a tie is broken by the mode. The
implementation takes the exact path somewhat more often than this (see the
method).

**Faithful cases.** Everywhere else, with \\( \eta \\) the smaller of \\(
2^{-34} \\) and \\( 2^{-97} \lvert y \rvert \\), the bound of
[the 64-bit exponentials](wide-exp.md):

| Mode    | Guarantee                                                                         |
| ------- | --------------------------------------------------------------------------------- |
| nearest | \\( \lvert r - y \rvert \le \tfrac{1}{2} + \eta \\)                               |
| `Floor` | \\( r \le y \\) and \\( y - r < 1 + 2\eta \\)                                     |
| `Ceil`  | \\( r \ge y \\) and \\( r - y < 1 + 2\eta \\)                                     |
| `Trunc` | `Floor` for a positive result, `Ceil` for a negative one; never the opposite sign |

The result is `None` when the value selected by these rules is not a raw value
of the format. A magnitude far below one step gives zero, or one step away from
zero in the mode that rounds away from it.

**Against the 32-bit powers.** On an argument that both widths hold, the two
results are equal wherever the 32-bit contract is a fixed case or a correct
rounding. Elsewhere neither is correctly rounded, and they differ by one step at
most: the 64-bit allowance is the smaller.

## The method

Let \\( S \\) be the scale of the format, \\( a \\) the magnitude of the raw
value and \\( e = \lvert n \rvert \\). The sign of the result is that of \\( x
\\) when \\( n \\) is odd.

**Exact path.** \\( a / S \\) is reduced to \\( p / q \\) as on 32 bits: the
common divisor of \\( a \\) and \\( S \\) is a power of two in binary, and a
power of two times a power of five in decimal. The reduction has no division,
which a 32-bit processor does in software for 64-bit words: the twos are a shift
by the trailing zeros of \\( a \\), capped at those of \\( S \\); a value \\( x
\\) is a multiple of five exactly when its product by the inverse of five modulo
\\( 2^{64} \\) is at most \\( \lfloor (2^{64} - 1) / 5 \rfloor \\), and that
product is then \\( x / 5 \\) (the multiplication by an odd number is a
bijection of the residues, and it sends the multiples \\( 5 t \\) to \\( t \\));
\\( q \\) is the product of the factors of \\( S \\) that \\( a \\) did not
take. Let \\( u / v \\) be \\( p / q \\) for \\( n > 0 \\) and \\( q / p \\) for
\\( n < 0 \\). The magnitude of the result is

\\[ \lvert y \rvert = \frac{S u^e}{v^e}. \\]

The denominator is never formed. \\( v \\) is written \\( 2^\alpha 5^\beta w
\\), and the exponents \\( \alpha e \\) and \\( \beta e \\) are compared with
those of \\( S = 2^\sigma 5^\tau \\): each prime stays on one side of the
fraction only.

\\[ \text{den} = 2^{\max(\alpha e - \sigma, 0)} 5^{\max(\beta e - \tau, 0)} w^e,
\qquad \text{num} = u^e 2^{\max(\sigma - \alpha e, 0)} 5^{\max(\tau - \beta e,
0)}. \\]

\\( u^e \\) is computed on 128 bits, as \\( h \cdot h \\) or \\( h \cdot h \cdot
u \\) with \\( h = u^{\lfloor e / 2 \rfloor} \\), which fits 64 bits whenever
the power fits 128. If the numerator is below \\( 2^{127} \\) and the
denominator at most \\( 2^{63} \\), the 128-bit rounded division of
[the 64-bit types](wide.md) gives the correctly rounded result, or `None` when
it leaves the range.

This covers the three rules above. Powers below \\( 2^{63} \\) give a
denominator below \\( 2^{63} \\) and a numerator below \\( 2^{63} S < 2^{126}
\\). For a square, \\( v = q \\) divides \\( S \\): the fraction is \\( a^2 / S
\\) reduced, with a numerator of at most \\( a^2 \le 2^{126} \\) and a
denominator of at most \\( S \\).

**Why the other cases can be approximated.** Suppose the exact path does not
apply. The fraction is in lowest terms, since \\( u \\) and \\( v \\) have no
common factor and each prime of the scale was kept on one side.

- If the denominator is above \\( 2^{63} \\), the result is neither an integer
  nor halfway between two integers.
- Otherwise the numerator is at least \\( 2^{127} \\): the result is at least
  \\( 2^{64} \\) steps, out of range, and the approximation returns `None` too,
  since its relative error is far below one half.

So no exact value and no tie ever reaches the approximation.

**A fractional exponent.** The exponent \\( y = c / S \\) is reduced to \\( \pm
e / b \\) like the base. For \\( b = 1 \\) the integer power is taken. Otherwise
the integer roots \\( s \\) and \\( t \\) of \\( p \\) and \\( q \\) of the
order \\( b \\) are taken as on 32 bits, by the same function
([Powers](pow.md)): that of \\( q \\) from its exponents of two and of five,
without a search, and that of \\( p \\), only when \\( q \\) has one, by the
count of its trailing zeros, a test of its residue, exact square roots and, for
a decimal order, a search of at most twelve steps. If both exist, the exact path
is tried on \\( (s / t)^{\pm e} \\).

**Approximate path.** \\( \lvert y \rvert = 2^{t} S \\) with \\( t = n \lambda
\\) for the integer power and \\( t = c \lambda / S \\) for the fractional one,
where \\( \lambda = \log_2 (a / S) \\).

1. **Logarithm.** \\( \lambda \\) is returned as a sign, a mantissa \\( M \\)
   with \\( 2^{127} \le M < 2^{128} \\) and a shift, with a relative error below
   \\( 2^{-109} \\). A relative precision is needed because \\( \lambda \\) is
   multiplied by an exponent of up to 63 bits, and it cannot come from a
   difference of two logarithms when \\( a \\) is close to \\( S \\). So there
   are two branches, on \\( d = \lvert a - S \rvert \\):
   - **Beside one**, \\( d < \lfloor S / 2^{14} \rfloor \\). \\( \rho = \pm d /
     S \\) is the product of \\( d \\) by the stored inverse of the scale, to
     128 significant bits, and \\( \lambda = \rho \cdot \log_2 (1 + \rho) / \rho
     \\), with the last factor from the Taylor series to the degree 11.
   - **Away from one.** \\( \log_2 a \\) comes from the two tables of
     [the 64-bit logarithms](wide-log.md), which leave \\( 1 + \rho \\) with \\(
     0 \le \rho < 2^{-10.95} \\) exactly, and from the same series; all in units
     of \\( 2^{-126} \\). \\( \log_2 S \\) is subtracted: an integer in binary,
     a table of 19 values in decimal.

   The series is evaluated by Horner's rule on magnitudes, each term added or
   subtracted by the sign of \\( \rho \\): the factor of the degrees 6 to 11 on
   64 bits, in units of \\( 2^{-62} \\), and the degrees 5 to 1 on 128 bits.
2. **Exponent.** For a fractional exponent \\( M \\) is first multiplied by the
   inverse of the scale (the high 128 bits of the product). Then it is
   multiplied by the magnitude of the exponent, exactly, on 192 bits. The
   product is split into an integer \\( k \\) and a fraction of 128 bits,
   truncated. A product above 1000 in magnitude is out of range on one side or
   the other.
3. **Exponential.** \\( 2^{k + f} S \\) is formed and rounded by the kernel of
   [the 64-bit exponentials](wide-exp.md), with its error interval for the
   directed modes. For a negative result the magnitude is rounded in the
   mirrored direction. The magnitude \\( 2^{63} \\) is accepted for a negative
   result: it is the lowest value.

The 128-bit products are those of the exponentials: three 64-bit by 64-bit
products, short of the true high half by less than 3.

## The derivation

**Logarithm away from one: below 7 units of \\( 2^{-126} \\).**

- The series stops at degree 11. The error is below the first neglected term,
  \\( \rho^{12} / (12 \ln 2) < 2^{-134} \\): less than one hundredth of a unit.
- The factor of the degrees 6 to 11, in units of \\( 2^{-62} \\): six
  coefficients rounded, five products truncated, \\( \rho \\) replaced by its
  high 64 bits; below 2 units. It is multiplied by \\( \rho^6 < 2^{-65} \\) in
  the result: less than one unit of \\( 2^{-126} \\).
- The degrees 5 to 1: each coefficient is rounded (half a unit) and each product
  is short by less than 3, and all but the last are then multiplied by \\( \rho
  \\). Below 3.1 units.
- The two table values: half a unit each. The table of \\( \log_2 S \\), in
  decimal: half a unit.
- When the difference is one or more, five low bits are dropped to make room for
  its integer part: a relative \\( 2^{-121} \\).

The sum is below \\( 0.01 + 1 + 3.1 + 1 + 0.5 < 7 \\) units. In this branch \\(
d / S > 2^{-14.03} \\) (the worst scale is \\( 10^5 \\), where the threshold is
6), so \\( \lvert \lambda \rvert > 2^{-13.5} \\) and the relative error is below

\\[ 7 \cdot 2^{-126} \cdot 2^{13.5} < 2^{-109.6}. \\]

**Logarithm beside one: a relative \\( 2^{-122} \\).** The inverse of the scale
is rounded to 128 significant bits (\\( 2^{-128} \\)); its product by \\( d \\)
drops less than two units of a value that is at least \\( 2^{126} \\) (\\(
2^{-125} \\)); the factor from the series carries the 3.1 units above on a value
above \\( 2^{126.5} \\) (\\( 2^{-124.8} \\)), and its truncation at degree 11 is
below \\( \rho^{11} < 2^{-154} \\); the last product is short by less than 3 on
a value above \\( 2^{124.5} \\) (\\( 2^{-122.9} \\)).

**Exponent: below \\( 2^{-102} \\).** The division by the scale, for a
fractional exponent, adds a relative \\( 2^{-124} \\). The product by the
exponent is exact, so \\( t \\) has the relative error of \\( \lambda \\), below
\\( 2^{-109.5} \\). The kernel returns `None` for \\( k \ge 64 \\) and zero or
one step for \\( k \le -130 \\) without reading the fraction, so the error
matters only for \\( \lvert t \rvert < 130 \\): below \\( 130 \cdot 2^{-109.5} <
2^{-102.4} \\). The fraction is truncated to \\( 2^{-128} \\), and for a
negative exponent its complement is taken one unit short: \\( 2^{-127} \\).

**Result.** The kernel of the exponentials reads an exponent that may be wrong
by \\( 2^{-100} \\) within its own allowance. In units of \\( 2^{-126} \\) of a
mantissa below 2, that error is at most \\( 2^{-100} \cdot \ln 2 \cdot 2^{127} <
2^{26.5} \\); the kernel itself is within \\( 2^{27} \\), and the scaling adds
one. The sum is below the \\( 2^{28} \\) by which the directed modes widen the
result (see [the derivation of the exponentials](wide-exp.md)). The power
inherits their bound: a relative \\( 2^{-97} \\) of the result and at most \\(
2^{-34} \\) of a step.

## Directed modes near a representable value

On the approximate path a directed mode may return the next value outward when
the true result lies within \\( 2\eta \\) of a representable value. The nearest
modes are not concerned. As for the exponentials this happens by chance for
large results, and systematically for small powers beside one in the finest
formats:

\\[ \left(1 + \frac{k}{S}\right)^n S = S + nk + \frac{n(n-1)k^2}{2S} + \dots \\]

is just above an integer. A square is exact. From the cube on, and for the
negative powers from \\( -2 \\) on (\\( n = -1 \\) is a fraction that the exact
path takes), `Floor` and `Trunc` return \\( S + nk - 1 \\) where the excess is
below the allowance, about \\( 2^{-98} S \\). Measured on the library for \\(
\lvert k \rvert \le 3 \\) and \\( \lvert n \rvert \le 12 \\):

| Formats                         | Concerned                                           |
| ------------------------------- | --------------------------------------------------- |
| `Fx64<F>` for \\( F \le 49 \\)  | none                                                |
| `Fx64<50>` to `Fx64<53>`        | 6, 28, 71 and 113 of the 126 pairs \\( (k, n) \\)   |
| `Fx64<54>` to `Fx64<62>`        | every pair with \\( n \ge 3 \\) or \\( n \le -2 \\) |
| `Dec64<D>` for \\( D \le 14 \\) | none                                                |
| `Dec64<15>`, `Dec64<16>`        | 2 and 113 of the 126 pairs                          |
| `Dec64<17>`, `Dec64<18>`        | every pair with \\( n \ge 3 \\) or \\( n \le -2 \\) |

`Ceil` is not affected, since the true value is just above a representable one.
For the opposite bases, beside minus one, the results are the opposites: with an
odd exponent it is `Ceil` and `Trunc` that step outward.

## Measured worst case

Against a reference computed with 256 fractional bits, on the samples of the
unit tests:

| Quantity                         | Derived bound             | Measured worst case       | Sample                                                                                                                                                                              |
| -------------------------------- | ------------------------- | ------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Logarithm \\( \log_2 (a / S) \\) | relative \\( 2^{-109} \\) | relative \\( 2^{-110} \\) | every format (82 scales); in each: small integers, both ends of the range, both sides of one at fourteen distances, the ends of the 32 table intervals at two exponents, 600 random |

The rest of the path is the kernel of the exponentials, whose measured error is
on [its page](wide-exp.md).

## Cost

Both paths start with the reduction of \\( a / S \\): two 64-bit divisions, and
in decimal up to eighteen divisions by five. The exact path strips the twos and
the fives of the denominator, takes up to four powers on 64 bits (at most 12
multiplications each: a power that fits has an exponent below 64) and one
128-bit product, then the 128-bit rounded division: a reciprocal of the divisor
and two 128-bit products. The approximate path is two exact products for the
reductions, six 64-bit and six 128-bit products for the series, three products
for the exponent, and the kernel of the exponentials. A fractional exponent adds
the two roots (at most five square roots of decreasing size, or a search of
twelve powers; most bases stop before any) and one 128-bit product. The
constants are 11 coefficients and a table of 19 logarithms, about 0.6 kilobyte,
beside the tables of the exponentials and of the logarithms, which are shared.
The figures are in [What an operation costs](../guide/cost.md).

Monotonicity is not claimed for these functions.

## Checked by

- Unit tests in `src/pow64.rs`: every constant is recomputed by the reference
  (`tables_are_the_documented_values`, `scales_are_consistent`); the measurement
  above is asserted against the derived bound
  (`logarithm_is_within_its_derived_bound`); `change_of_method`,
  `leading_zeros_of_two_limbs`, `exponent_is_split_into_integer_and_fraction`;
  the exact path with one column per mode (`exact_path_rounds_once`,
  `squares_beside_one_round_once`) and at its limits (`exact_path_limits`,
  `wide_powers_fit_or_not`, `product_by_a_word`, `exact_powers_fit_or_not`,
  `exact_roots`, `lowest_terms_with_the_scale`,
  `reduced_keeps_the_exponents_of_the_denominator`,
  `fifth_is_the_exact_division`); `trivial_cases`, `lowest_value`, and
  `directed_modes_beside_one`, which pins the table above at \\( k = 1 \\) with
  one column per mode.
- Unit test `magnitude_of_the_lowest_value` in `src/exp64.rs`: the kernel at the
  magnitude \\( 2^{63} \\).
- Unit tests `powi_known_values` and `pow_known_values` (`src/fx64.rs`,
  `src/dec64.rs`): values from an independent high-precision computation, one
  column per mode.
- Oracle tests `powi64_*` and `pow64_*`: random arguments and modes in six
  formats of each type, checked against the stated contract; a square against
  `checked_mul`; an integer exponent against `checked_powi`; the symmetry of an
  odd power. `pow64_narrow_*`: the 32-bit powers, in four formats of each type.
- Grid tests `grid_powi64` and `grid_pow64`: every `F` and every `D`, every
  mode; the six results of one power checked against each other.
- Exhaustive tests `powi64_small_arguments` and `pow64_small_arguments`: every
  small base with every small exponent in four small formats.
- Kani harnesses `pow64_exponent_total`, `pow64_log_total`,
  `pow64_log_total_dec`, `pow64_wide_power_small`, `pow64_times_small_limbs`,
  `pow64_reduced`, `pow_root_small`, `pow_root_square_total`,
  `pow_root_large_index`, `pow_scale_root`, `pow_even_power_residue`,
  `powi64_trivial`, `powi64_square_is_the_product`, `pow64_of_zero` and
  `pow64_of_zero_dec`: see [Proofs](../guide/proofs.md) for their input domains.
  The value of a power outside the fixed cases is tested, not proved.
