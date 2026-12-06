# Decimal arithmetic

`Dec32<D>` holds \\( v = r \cdot 10^{-D} \\). This chapter states what each
operation computes on the raw integers, and why the result is what the name
promises. Throughout, \\( a \\) and \\( b \\) are the raw values of the
operands, \\( \rho \\) is the rounding mode passed by the caller, and \\(
\operatorname{fit}(x) \\) is `Some(x)` when \\( x \\) is in the `i32` range and
`None` otherwise.

## Exact operations

| Operation                             | Raw result                                                                  | Value                         |
| ------------------------------------- | --------------------------------------------------------------------------- | ----------------------------- |
| `checked_add`, `checked_sub`          | \\( \operatorname{fit}(a \pm b) \\)                                         | exact sum or difference       |
| `checked_neg`, `checked_abs`          | \\( \operatorname{fit}(-a) \\), \\( \operatorname{fit}(\lvert a \rvert) \\) | exact                         |
| `checked_mul_int(k)`                  | \\( \operatorname{fit}(a k) \\)                                             | exact product with an integer |
| `checked_from_int(i)`                 | \\( \operatorname{fit}(i \cdot 10^D) \\)                                    | the integer \\( i \\)         |
| comparison                            | comparison of \\( a \\) and \\( b \\)                                       | order of the values           |
| `checked_rescale` to \\( D' \ge D \\) | \\( \operatorname{fit}(a \cdot 10^{D'-D}) \\)                               | the same value, more digits   |

Each of these is an integer identity (see
[Numbers as scaled integers](representation.md)). The only failure is the range,
and `None` reports it. The `saturating_` forms return the nearest end of the
range instead.

The negative end deserves one remark. The range is not symmetric: \\( -2^{31}
\\) is a raw value and \\( 2^{31} \\) is not. So `checked_neg` and `checked_abs`
fail for `MIN`, and only for `MIN`.

## Rounded operations

| Operation                             | Raw result                                                                                   |
| ------------------------------------- | -------------------------------------------------------------------------------------------- |
| `checked_div_int(k, ρ)`               | \\( \operatorname{fit}(\rho(a / k)) \\), `None` for \\( k = 0 \\)                            |
| `round_to_int(ρ)`                     | \\( \rho(a / 10^D) \\)                                                                       |
| `checked_rescale` to \\( D' \lt D \\) | \\( \rho(a / 10^{D-D'}) \\)                                                                  |
| `checked_mul_to(b, ρ)`                | \\( \operatorname{fit}(\rho(a b \cdot 10^{D_3 - D_1 - D_2})) \\)                             |
| `checked_div_to(b, ρ)`, `checked_div` | \\( \operatorname{fit}(\rho(a \cdot 10^{D_3 + D_2 - D_1} / b)) \\), `None` for \\( b = 0 \\) |

Each is one exact rational followed by one rounding, so the error bounds of
[R3](rounding.md#r3-error-bounds) apply directly, in units of the step of the
result: less than one step for a directed mode, at most half a step for a
nearest mode.

`round_to_int` and the narrowing rescale never fail: dividing by a number \\(
\ge 1 \\) cannot increase the magnitude, and by R1 and R4 rounding a value
between two integers of the range stays between them.

## Multiplying two decimals

Let \\( x = a \cdot 10^{-D_1} \\) and \\( y = b \cdot 10^{-D_2} \\). Their
product is

\\[ x y = a b \cdot 10^{-(D_1 + D_2)}. \\]

The integer \\( a b \\) is exact, and the product is a decimal with \\( D_1 +
D_2 \\) digits. Nothing has been rounded yet. The caller chooses the format of
the result, `Dec32<D3>`, and the raw result is

\\[ c = \rho\left(a b \cdot 10^{D_3 - D_1 - D_2}\right). \\]

- If \\( D_3 \ge D_1 + D_2 \\) the argument is an integer and the result is
  exact; the mode is not used.
- Otherwise there is exactly one rounding, of the exact product, to \\( D_3 \\)
  digits.

**The intermediate fits.** \\( \lvert a b \rvert \le 2^{31} \cdot 2^{31} =
2^{62} \\), inside `i64`. The divisor \\( 10^{D_1 + D_2 - D_3} \\) is at most
\\( 10^{18} \lt 2^{63} \\). No 128-bit arithmetic is needed.

```rust
use safenum::{Dec32, Rounding};

let price = Dec32::<2>::from_raw(1999); // 19.99
let rate = Dec32::<3>::from_raw(175); // 0.175
// Exact product: 3.49825, five digits.
let exact: Option<Dec32<5>> = price.checked_mul_to(rate, Rounding::Floor);
assert_eq!(exact, Some(Dec32::from_raw(349_825)));
// Rounded once to two digits.
let tax: Option<Dec32<2>> = price.checked_mul_to(rate, Rounding::NearestTiesEven);
assert_eq!(tax, Some(Dec32::from_raw(350)));
```

This is the operation to use for money-like and unit-price-like quantities,
where both factors are specified in decimal. It never passes through binary.

## Quotient of two decimals

For \\( a \\) with \\( D_1 \\) digits, \\( b \ne 0 \\) with \\( D_2 \\) digits
and a result with \\( D_3 \\) digits:

\\[ c = \rho\left(\frac{a \cdot 10^{D_3 + D_2 - D_1}}{b}\right). \\]

The exponent \\( e = D_3 + D_2 - D_1 \\) lies between -9 and 18. Unlike a
product, a quotient of decimals is in general not a decimal (\\( 1 / 3 \\)), so
there is no choice of \\( D_3 \\) that makes every result exact: the mode always
matters.

- If \\( e \ge 0 \\) the numerator \\( a \cdot 10^e \\) is formed first. If it
  does not fit in 64 bits, its magnitude is at least \\( 2^{63} \\); dividing by
  \\( \lvert b \rvert \le 2^{31} \\) leaves at least \\( 2^{32} \\), outside the
  `i32` range, and the result is `None` without computing anything wider.
- If \\( e \lt 0 \\) the divisor is scaled instead: \\( c = \rho(a / (b \cdot
  10^{-e})) \\), with \\( \lvert b \cdot 10^{-e} \rvert \le 2^{31} \cdot 10^9
  \lt 2^{61} \\).

In both cases the exact quotient is rounded once, by the rounded division of the
[previous chapter](division.md), and the error is that of the mode: less than
\\( 10^{-D_3} \\) for the directed modes, at most half of it for the nearest
modes. `checked_div_to`; `checked_div` is the case \\( D_1 = D_2 = D_3 \\).

```rust
use safenum::{Dec32, Rounding};

let distance = Dec32::<1>::from_raw(1234); // 123.4 km
let fuel = Dec32::<2>::from_raw(875); // 8.75 l
// 14.102857... km per litre, to three digits.
let down: Option<Dec32<3>> = distance.checked_div_to(fuel, Rounding::Floor);
let up: Option<Dec32<3>> = distance.checked_div_to(fuel, Rounding::Ceil);
assert_eq!(down, Some(Dec32::from_raw(14_102)));
assert_eq!(up, Some(Dec32::from_raw(14_103)));
// No quotient by zero.
let none: Option<Dec32<3>> = distance.checked_div_to(Dec32::<2>::ZERO, Rounding::Floor);
assert_eq!(none, None);
```

## Text

`parse` reads back exactly what `Display` writes: `parse(display(a)) = a` for
every value. The other direction is not an identity, since `parse` accepts more
than one text for a value (`-0`, `007.5`, a shorter fraction).

`Display` writes the sign, the integer part \\( \lfloor \lvert a \rvert / 10^D
\rfloor \\), a point, and the remainder \\( \lvert a \rvert \bmod 10^D \\)
padded to exactly \\( D \\) digits. For \\( D = 0 \\) there is no point.

`parse` accepts an optional `-`, at least one digit, and optionally a point
followed by one to \\( D \\) digits. It computes the raw value by Horner's rule
and pads the missing fractional digits with zeros. It **never rounds**: a text
with more than \\( D \\) fractional digits is an error (`TooManyDigits`), as is
a value outside the range (`OutOfRange`).

Consequently, for every value \\( x \\) of the format, \\(
\operatorname{parse}(\operatorname{display}(x)) = x \\); and two different
values never have the same text.

```rust
use safenum::{Dec32, ParseDecError};

let x: Dec32<2> = "-12.5".parse().unwrap();
assert_eq!(x.raw(), -1250);
assert_eq!(x.to_string(), "-12.50");
assert_eq!(Dec32::<2>::parse("0.125"), Err(ParseDecError::TooManyDigits));

// parse is a const fn: a threshold can be written as text.
const LIMIT: Dec32<2> = match Dec32::parse("130") {
    Ok(v) => v,
    Err(_) => panic!("bad literal"),
};
assert_eq!(LIMIT.raw(), 13_000);
```
