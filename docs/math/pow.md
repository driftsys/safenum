# Powers

`checked_powi` computes \\( x^n \\) for an integer \\( n \\) of either sign, and
`checked_pow` computes \\( x^y \\) for an exponent of the same format as \\( x
\\). Both exist on both types, and `checked_pow` with an exponent that is an
integer is `checked_powi`. This page treats the integer power first, then
[the fractional exponent](#a-fractional-exponent), which adds one step to the
same method.

The integer power has two paths. When the powers of the numerator and of the
denominator of \\( x \\) fit in 64 bits, and the result is then a fraction of
two 63-bit integers, it is computed exactly and rounded once. Otherwise it is a
faithful function of the [precision contract](functions.md), and this page
follows the four parts of that contract: the stated bound, its derivation, the
measured worst case, and the tests that enforce it.

```rust
use safenum::{Dec32, Fx32, Rounding};

let x: Dec32<4> = "1.05".parse().unwrap();
// 1.05^100 = 131.50125...
assert_eq!(x.checked_powi(100, Rounding::Floor).unwrap().to_string(), "131.5012");
assert_eq!(x.checked_powi(100, Rounding::Ceil).unwrap().to_string(), "131.5013");

// Exact results are exact in every mode.
let three = Fx32::<16>::checked_from_int(-3).unwrap();
let cube = Fx32::<16>::checked_from_int(-27).unwrap();
assert_eq!(three.checked_powi(3, Rounding::Floor), Some(cube));
assert_eq!(three.checked_powi(3, Rounding::Ceil), Some(cube));
```

## The stated bound

Let \\( y \\) be the true result in steps of the format, of either sign, and \\(
r \\) the raw value returned.

**Fixed cases.** \\( x^0 = 1 \\) for every \\( x \\), zero included. \\( 0^n = 0
\\) for \\( n > 0 \\), and `None` for \\( n < 0 \\). \\( x^1 = x \\).

**Correctly rounded cases.** Write \\( x = p / q \\) in lowest terms. The result
is the exact value rounded once, in every mode, when either holds:

- \\( p^{\lvert n \rvert} \\) and \\( q^{\lvert n \rvert} \\) are below \\(
  2^{33} \\);
- the exact result is a value of the format, or lies halfway between two.

So an exact result is returned exactly, and a tie is broken by the mode. The
implementation takes the exact path somewhat more often than this (see the
method).

**Faithful cases.** Everywhere else, with \\( \eta \\) the smaller of \\(
2^{-25} \\) and \\( 2^{-56} \lvert y \rvert \\):

| Mode    | Guarantee                                                                         |
| ------- | --------------------------------------------------------------------------------- |
| nearest | \\( \lvert r - y \rvert \le \tfrac{1}{2} + \eta \\)                               |
| `Floor` | \\( r \le y \\) and \\( y - r < 1 + 2\eta \\)                                     |
| `Ceil`  | \\( r \ge y \\) and \\( r - y < 1 + 2\eta \\)                                     |
| `Trunc` | `Floor` for a positive result, `Ceil` for a negative one; never the opposite sign |

The result is `None` when the value selected by these rules is not a raw value
of the format. A magnitude far below one step gives zero, or one step away from
zero in the mode that rounds away from it.

## The method

Let \\( S \\) be the scale of the format, \\( a \\) the magnitude of the raw
value and \\( e = \lvert n \rvert \\). The sign of the result is that of \\( x
\\) when \\( n \\) is odd.

**Exact path.** \\( a / S \\) is reduced to \\( p / q \\): the common divisor of
\\( a \\) and \\( S \\) is a power of two in binary, and a power of two times a
power of five in decimal, so no general algorithm is needed. Let \\( u / v \\)
be \\( p / q \\) for \\( n > 0 \\) and \\( q / p \\) for \\( n < 0 \\). The
magnitude of the result is

\\[ \lvert y \rvert = \frac{S u^e}{v^e}. \\]

\\( u^e \\) and \\( v^e \\) are computed by squaring and multiplying, with a
check for overflow at each step. The scale is reduced against \\( v^e \\) in the
same way as above. If the numerator and the denominator are both below \\(
2^{63} \\), the rounded division of the library gives the correctly rounded
result.

**Why the other cases can be approximated.** Suppose the exact path does not
apply. The fraction above is then in lowest terms, since \\( u \\) and \\( v \\)
have no common factor and the scale was reduced against \\( v^e \\).

- If the denominator is 1 or 2, the numerator is at least \\( 2^{63} \\): the
  result is far out of range, and the approximation returns `None` too.
- If the denominator is above 2, the result is neither an integer nor halfway
  between two integers.

So no exact value and no tie ever reaches the approximation.

**Approximate path.** \\( \lvert y \rvert = 2^{t} S \\) with \\( t = n \log_2 (a
/ S) \\).

1. **Logarithm.** \\( \log_2 a \\) is computed in units of \\( 2^{-120} \\), on
   128 bits held as two halves. Two reductions bring the argument close to one.
   The first is that of the [logarithms](log.md): a 32-entry table gives \\( m
   c_i = 1 + r_1 \\) with \\( \lvert r_1 \rvert < 1/64 \\). The second
   multiplies by a 33-bit approximation of \\( 1 / (1 + j / 2048) \\), where \\(
   j \\) is \\( r_1 \\) rounded to 11 fractional bits (65 values), and gives \\(
   1 + r_2 \\) exactly on 96 bits, with \\( \lvert r_2 \rvert < 2^{-11.977} \\).
   Then \\[ \log_2 m = -\log_2 c_i - \log_2 c'_j + \log_2 (1 + r_2), \\] with
   the last term from the Taylor polynomial of degree 8, evaluated by Horner's
   rule. The sum is kept on 128 bits, in units of \\( 2^{-124} \\), and stays
   below \\( 2^{126} \\); \\( \lvert r_2 \rvert \\) is an integer below \\(
   2^{83} \\) in units of \\( 2^{-94} \\). Each step is the exact product of the
   two, shifted right by 94 bits and truncated.
2. **Exponent.** \\( \log_2 S \\) is subtracted (an integer in binary, a table
   in decimal), and the difference is multiplied by \\( e \\). The product is
   exact. It is split into an integer \\( k \\) and a fraction kept on 64 bits.
   A product of \\( 2^8 \\) or more is out of range on one side or the other.
3. **Exponential.** \\( 2^{k + f} S \\) is formed and rounded by the kernel of
   the [exponentials](exp.md), with its error interval for the directed modes.
   For a negative result the magnitude is rounded in the mirrored direction.

## The derivation

**Logarithm: below 760 units of \\( 2^{-120} \\)**, that is \\( 2^{-110.4} \\).

- The polynomial stops at degree 8. The neglected terms sum to less than \\(
  \lvert r_2 \rvert^9 / (9 \ln 2) \cdot 1.001 \\), which is below 757.4 units at
  the largest \\( r_2 \\). This is the whole error, to within two units:
- the two table values are rounded to \\( 2^{-124} \\); each coefficient is
  rounded and each product truncated at \\( 2^{-124} \\), and all but the last
  are then multiplied by \\( \lvert r_2 \rvert \\); the sum is truncated to \\(
  2^{-120} \\), which adds less than one unit.

In decimal the table of \\( \log_2 S \\) adds half a unit.

**Exponent: below \\( 2.01 \cdot 2^{-64} \\).** The error of the logarithm is
multiplied by \\( e \le 2^{31} \\): at most \\( 2^{-79} \\). The fraction is
truncated to 64 bits, and for a negative exponent its complement is taken one
unit short: at most \\( 2 \cdot 2^{-64} \\).

**Result.** The kernel of the exponentials allows an exponent error of \\( 66
\cdot 2^{-64} \\) within its own bound (see [its derivation](exp.md)): the power
is well inside it, and inherits the bound of the exponentials, a relative \\(
2^{-56} \\) of the result and at most \\( 2^{-25} \\) of a step.

## Directed modes near a representable value

On the approximate path a directed mode may return the next value outward when
the true result lies within \\( 2\eta \\) of a representable value. The nearest
modes are not concerned. This happens by chance for large results in the finest
formats, as for the [exponentials](exp.md), and systematically for small powers
beside one.

In `Fx32<30>`, the cube of the value one raw step above one is

\\[ (1 + 2^{-30})^3 \cdot 2^{30} = 2^{30} + 3 + 3 \cdot 2^{-30} + \dots \\]

The square is exact arithmetic, but the cube is not a fraction of two 63-bit
integers. The true result exceeds the raw value \\( 2^{30} + 3 \\) by \\( 3
\cdot 2^{-30} \\), less than the allowance: `Floor` returns \\( 2^{30} + 2 \\).
In general \\( (1 + k/S)^n S = S + nk + n(n-1)k^2 / (2S) + \dots \\), just above
an integer. This concerns `Floor` and `Trunc` only, in three formats, for these
exponents (complete for \\( \lvert k \rvert \le 3 \\) and \\( \lvert n \rvert
\le 12 \\)):

| Format     | \\( k = 1 \\)      | \\( k = -1 \\)       | \\( k = 2 \\) | \\( k = -2 \\) |
| ---------- | ------------------ | -------------------- | ------------- | -------------- |
| `Fx32<30>` | -3, -2, 3, 4, 5, 6 | -5, -4, -3, -2, 3, 4 | 3             | -2             |
| `Fx32<29>` | 3                  | -2                   | none          | none           |
| `Dec32<9>` | -3, -2, 3, 4, 5    | -4, -3, -2, 3, 4     | 3             | -2             |

The allowance follows the power of two at or below the result: it is half as
wide just below \\( S \\) as just above, which is why the columns \\( k = 1 \\)
and \\( k = -1 \\) differ.

`Ceil` is not affected, since the true value is just above a representable one,
not just below. For the opposite bases, beside minus one, the results are the
opposites: with an odd exponent it is `Ceil` and `Trunc` that step outward, by
one step, for the same exponents.

## Measured worst case

Against a reference computed with 256 fractional bits, on the samples of the
unit tests:

| Quantity                   | Derived bound | Measured worst case | Sample                                                                                                                                         |
| -------------------------- | ------------- | ------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------- |
| Logarithm \\( \log_2 a \\) | 760 units     | 757.4 units         | every integer up to 4096, the ends of the 32 intervals of the first table, both sides of every boundary of the second reduction, 20 000 random |

A unit is \\( 2^{-120} \\). The worst case is at a boundary of the second
reduction, where \\( r_2 \\) is largest (\\( a = 1073745918 \\)): the bound is
nearly reached, as expected of a truncation error. The rest of the path is the
kernel of the exponentials, whose measured error is on [its page](exp.md).

## Cost

Both paths start with the reduction of \\( a / S \\): a shift, and in decimal up
to nine exact divisions by five, each one multiplication by the inverse of five
modulo \\( 2^{64} \\), and as many multiplications by five for the part of the
scale that is left. There is no division by the common divisor. The exact path
then takes at most 13 multiplications of 64-bit integers for each of the two
powers (a power that fits has an exponent of at most 63, and one that does not
overflows by the seventh squaring), the reduction of the scale again, and the
rounded division. The approximate path is two products for the reductions, eight
products of 128 bits by 96 bits for the polynomial (each is twelve 32-bit by
32-bit multiplications: the multiplier has three words, and a product of 128
bits by 128 bits would take sixteen), two products for the exponent, and the
kernel of the exponentials. There is no division after the reduction. The
constants are tables of 32 and 65 values of 128 bits, 65 values of 64 bits, 8
coefficients and 10 decimal constants: about 2.4 kilobytes.

Monotonicity is not claimed.

## A fractional exponent

`checked_pow(exp, mode)` takes an exponent \\( y \\) of the same format as \\( x
\\).

```rust
use safenum::{Dec32, Rounding};

let d = |s: &str| s.parse::<Dec32<4>>().unwrap();
// 2^0.5 = 1.41421356...
assert_eq!(d("2").checked_pow(d("0.5"), Rounding::Floor), Some(d("1.4142")));
assert_eq!(d("2").checked_pow(d("0.5"), Rounding::Ceil), Some(d("1.4143")));
// A rational result is exact: 1.21^0.5 = 1.1 and 0.25^-1.5 = 8.
assert_eq!(d("1.21").checked_pow(d("0.5"), Rounding::Ceil), Some(d("1.1")));
assert_eq!(d("0.25").checked_pow(d("-1.5"), Rounding::Floor), Some(d("8")));
// No real power of a negative number, unless the exponent is an integer.
assert_eq!(d("-2").checked_pow(d("0.5"), Rounding::Floor), None);
assert_eq!(d("-2").checked_pow(d("3"), Rounding::Floor), Some(d("-8")));
```

### The stated bound

**Fixed cases.** If \\( y \\) is an integer, the result is that of
`checked_powi`, with all its guarantees; so \\( x^0 = 1 \\) for every \\( x \\).
Otherwise: \\( 0^y = 0 \\) for \\( y > 0 \\) and `None` for \\( y < 0 \\); a
negative \\( x \\) gives `None`; \\( 1^y = 1 \\).

**Correctly rounded cases.** Write \\( y = n / b \\) in lowest terms, with \\( b
\ge 2 \\). The result is rational exactly when \\( x = (s / t)^b \\) for a
fraction \\( s / t \\) in lowest terms, and it is then \\( (s / t)^n \\). In
that case the result is the exact value rounded once when \\( s^{\lvert n
\rvert} \\) and \\( t^{\lvert n \rvert} \\) are below \\( 2^{33} \\), and
whenever it is a value of the format or lies halfway between two. So \\( 4^{1/2}
= 2 \\), \\( 0.25^{-3/2} = 8 \\) and \\( 32^{1/5} = 2 \\) are exact in every
mode.

**Faithful cases.** Everywhere else the bound is that of the integer power, with
the same \\( \eta \\) and the same rule for `None`. The result is positive, so
`Trunc` is `Floor`.

### The method

Let \\( a \\) be the raw value of \\( x \\) and \\( c \\) that of \\( y \\). The
common divisor of \\( \lvert c \rvert \\) and \\( S \\) gives \\( n / b \\); if
\\( b = 1 \\) the integer power is called.

**Exact path.** \\( a / S \\) is reduced to \\( p / q \\). The denominator \\( q
\\) divides the scale, so it is \\( 2^i 5^j \\), and the reduction gives \\( i
\\) and \\( j \\). It has a \\( b \\)-th root exactly when \\( b \\) divides
both, and the root is then \\( 2^{i / b} 5^{j / b} \\): nothing is searched, and
in a binary format the root is a shift. When \\( q \\) has no root, \\( p \\) is
not examined. If both roots exist, the exact path of the integer power is taken
with \\( s / t \\) and the exponent \\( n \\).

**The root of the numerator.** The integer \\( s \\) with \\( s^b = p \\) is
unique when it exists. It is looked for in steps, each of which can show that
there is none.

1. Only 0 and 1 have a root of an order \\( b \ge 64 \\): the power of any other
   integer is at least \\( 2^{64} \\).
2. Write \\( p = 2^z m \\) with \\( m \\) odd. By unique factorisation \\( p \\)
   has a root only if \\( b \\) divides \\( z \\), and the root is then \\( 2^{z
   / b} \\) times the root of \\( m \\), which is odd.
3. Write \\( b = 2^v c \\) with \\( c \\) odd. For \\( v \ge 1 \\), a root \\( r
   \\) of \\( m \\) gives \\( m = u^{2^v} \\) with \\( u = r^c \\) odd, and then
   \\( m \equiv 1 \pmod{2^{v + 2}} \\). The square of an odd integer \\( 2k + 1
   \\) is \\( 4k(k + 1) + 1 \\), which is one modulo 8; and if \\( w = 1 + 2^n k
   \\) with \\( n \ge 3 \\), then \\( w^2 = 1 + 2^{n + 1} k + 2^{2n} k^2 \\) is
   one modulo \\( 2^{n + 1} \\). So a value of \\( m \\) that is not one modulo
   \\( 2^{v + 2} \\) has no root: for a square root, seven odd values out of
   eight stop here.
4. The \\( v \\) square roots are taken one after the other with the integer
   square root and its remainder ([Square root](sqrt.md)). An integer with a
   root of an even order \\( b \\) is the square of an integer with a root of
   the order \\( b / 2 \\), and that integer is its square root: a remainder
   that is not zero ends the search.
5. For \\( c > 1 \\), the \\( c \\)-th root \\( r \\) of what is left, \\( n
   \\), is searched. Its leading bit is known: \\( \lfloor \log_2 r \rfloor =
   \lfloor \lfloor \log_2 n \rfloor / c \rfloor \\), since \\( 2^k \le r <
   2^{k + 1} \\) is \\( 2^{kc} \le n < 2^{(k + 1)c} \\). Each bit below is kept
   when the exact integer power of the candidate stays at or below \\( n \\),
   which gives \\( \lfloor n^{1 / c} \rfloor \\); it is the root when its power
   is \\( n \\).

The order \\( b \\) divides the scale. In a binary format it is a power of two:
\\( c = 1 \\), and there is no search at all. In a decimal format \\( c \\) is a
power of five, and the search is at most six steps on 32 bits and twelve on 64
(\\( \lfloor 31 / 5 \rfloor \\) and \\( \lfloor 63 / 5 \rfloor \\)). The 64-bit
types call the same function ([Powers on 64 bits](wide-pow.md)).

**Why the other cases can be approximated.** If one of the roots does not exist,
\\( x^y \\) is irrational: by unique factorisation, \\( (p / q)^{n / b} \\) with
\\( n \\) and \\( b \\) coprime is rational only if every prime of \\( p \\) and
of \\( q \\) has an exponent divisible by \\( b \\). An irrational result is
neither a value of the format nor halfway between two. If the roots exist and
the exact path does not conclude, the argument of the integer power applies to
\\( (s / t)^n \\). So here too no exact value and no tie reaches the
approximation.

**Approximate path.** \\( x^y S = 2^{t} S \\) with \\( t = c \log_2 (a / S) / S
\\).

1. **Logarithm.** The same as for the integer power.
2. **Division by the scale.** In binary the inverse is \\( 2^{127} \\) and the
   product is the logarithm itself; the division is the position of the binary
   point. In decimal the logarithm is multiplied by a 128-bit inverse of \\(
   10^D \\), rounded down, and the product truncated: no division. With \\(
   2^\beta \le S < 2^{\beta + 1} \\), the quotient is kept in units of \\(
   2^{-120 - \beta} \\), so it has the relative precision of the logarithm.
3. **Exponent.** The quotient is multiplied by \\( \lvert c \rvert \\), shifted
   left by \\( 30 - \beta \\) bits so that the product is in units of \\(
   2^{-150} \\) in every format. The integer power uses the same routine, with
   \\( e \cdot 2^{30} \\). The product is exact; it is split into an integer and
   a fraction on 64 bits.
4. **Exponential.** As for the integer power.

### The derivation

The error of the logarithm, at most 760.5 units of \\( 2^{-120} \\), is divided
by \\( S \\) and multiplied by \\( \lvert c \rvert \le 2^{31} \\): at most \\(
2^{-79} \\), as for the integer power (and less by a factor \\( S \\)). The
truncation of the quotient is below one unit of \\( 2^{-120 - \beta} \\), and
the relative error of the inverse of the scale, below \\( 2^{-126} \\), adds a
quarter of a unit; multiplied by \\( \lvert c \rvert \le 2^{31} \\), they add
less than \\( 2^{-88} \\). The fraction is truncated and complemented as before:
the exponent error stays below \\( 2.01 \cdot 2^{-64} \\), and the result
inherits the bound of the exponentials.

### Measured worst case

| Quantity                             | Derived bound | Measured worst case | Sample                                                                                        |
| ------------------------------------ | ------------- | ------------------- | --------------------------------------------------------------------------------------------- |
| Logarithm divided by a decimal scale | 762 units     | 635 units           | every `D` from 1 to 9; the worst argument of the logarithm, the values beside one, 300 random |

A unit is \\( 2^{-120 - \beta} \\). In binary the division is exact, and the
measurement is that of the logarithm above.

### Directed modes near a representable value

An irrational result can lie within \\( 2\eta \\) of a representable value, and
a directed mode then returns the next value outward. This is systematic for
square roots of values beside one in the finest formats:

\\[ \sqrt{1 + 2k/S} \cdot S = S + k - \frac{k^2}{2S} + \dots \\]

lies just below the integer \\( S + k \\). In `Fx32<30>` with \\( k = 1 \\), the
distance is \\( 2^{-31} \\): `Ceil` returns \\( S + 2 \\), `Floor` and the
nearest modes are right. The same happens for the exponent of one raw step
beside one, \\( (1 \pm 1/S)^{\pm 1/S} S = S \pm 1/S + \dots \\), in the formats
whose scale exceeds \\( 2^{28} \\), where the distance \\( 1/S \\) to the
integer is inside the allowance: `Fx32<29>`, `Fx32<30>` and `Dec32<9>` for every
combination of the two signs, `Fx32<28>` for some of them. Coarser formats round
these cases correctly. A nearest mode can also apply its tie rule to a result
that is within \\( \eta \\) of a tie without being one: the three nearest modes
may then differ, each within its bound. A test pins these cases. `checked_sqrt`
is correctly rounded and has no such case: prefer it for a square root.

### Cost

The root of the denominator costs two small divisions. That of the numerator, if
it is looked for, costs at most four square roots of decreasing size on 32 bits
(of 16, 8, 4 and 2 steps) or a search of six integer powers, and most numerators
stop at the count of trailing zeros or at the residue. Then either the exact
path of the integer power, or its approximate path with one more 128-bit product
for the division by the scale. The constants add ten 128-bit inverses and their
ten bit counts: 200 bytes.

## Checked by

- Unit tests in `src/pow.rs`: every constant is recomputed by the reference
  (`tables_are_the_documented_values`); the measurement above is asserted
  against its derived bound (`kernel_is_within_its_derived_bound`);
  `exact_powers_fit_or_not`, `fifth_is_the_exact_division`,
  `common_divisor_with_the_scale`, `exact_path_stops_at_63_bits` and
  `exact_path_rounds_once` (one column per mode, both signs) cover the exact
  path; `exponent_is_split_into_integer_and_fraction` the exponent of the
  approximate path; `trivial_cases` the fixed cases;
  `small_powers_beside_one_step_outward_in_the_finest_formats` pins the table
  above.
- Unit tests `mul_shr_is_the_shifted_product` and
  `mul_shr94_is_the_shifted_product` in `src/wide.rs` for the 128-bit products;
  `kernel_is_the_one_of_the_full_products` in `src/pow.rs`: the logarithm is,
  bit for bit, the one that full products of 128 bits by 128 bits give.
- Unit tests `powi_known_values` (`src/fx.rs`, `src/dec.rs`): values from exact
  rational arithmetic, and from an independent high-precision computation for
  the large exponents; ties, both signs, both ends of the range.
- Oracle tests `powi_*`: random bases and exponents in six formats of each type,
  bases beside one with exponents up to \\( 2^{31} - 1 \\). The exact result is
  recomputed in 128-bit arithmetic where it fits, and the faithful bound is
  checked against the reference elsewhere.
- Grid test `grid_powi`: every `F` and every `D`, every mode; the six results of
  one power checked against each other.
- Exhaustive test `powi_small_arguments`: every raw value from -120 to 120 with
  every exponent from -24 to 24, in four small formats.
- For the fractional exponent: unit tests `exact_roots`,
  `root_is_the_one_of_the_search` (the root against the bit-by-bit search it
  replaced, for every index), `root_refuses_at_each_step`,
  `residue_of_an_even_power`, `root_search_finds_the_root_from_its_leading_bit`,
  `root_of_a_product_of_twos_and_fives`, `lowest_terms_with_the_scale`,
  `scales_are_consistent`, `scaled_logarithm_is_within_its_derived_bound`,
  `fractional_power_fixed_cases`, `fractional_power_of_exact_roots_rounds_once`
  (one column per mode) and `square_roots_beside_one_step_outward` in
  `src/pow.rs`; `pow_known_values` (`src/fx.rs`, `src/dec.rs`), from an
  independent computation with 600 bits; oracle tests `pow_*` (any pair, bases
  beside one with exponents that reach the whole range, exact powers, and the
  agreement with `checked_powi` on integers); grid test `grid_pow` (every `F`
  and `D`, every mode); exhaustive test `pow_small_arguments` (every raw base
  from -8 to 130 with every raw exponent from -70 to 70, in four small formats).
- Kani harnesses: see [Proofs and their limits](../guide/proofs.md).

The reference (`tests/common/big.rs`) shares nothing with the implementation: it
computes the logarithm of an integer from an `atanh` series and the exponential
from its Taylor series, on big integers.
