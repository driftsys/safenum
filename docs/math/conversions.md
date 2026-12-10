# Conversions between decimal and binary

A conversion changes the step of a value from \\( 10^{-D} \\) to \\( 2^{-F} \\)
or back. Since the two grids do not coincide (see
[Why two types](representation.md#why-two-types)), a conversion is a rounding.
This chapter states exactly what is computed, how large the error can be, when
there is none, and when the result leaves the range.

## Decimal to binary

Let \\( v = r \cdot 10^{-D} \\). The binary raw value closest to it would be \\(
v / 2^{-F} \\), which is the rational number

\\[ x = \frac{r \cdot 2^F}{10^D}. \\]

The conversion rounds it: \\( y = \rho(x) \\). `checked_to_fx` returns \\(
\operatorname{fit}(y) \\) and `saturating_to_fx` returns \\(
\operatorname{sat}(y) \\).

**Intermediate.** \\( \lvert r \cdot 2^F \rvert \le 2^{31} \cdot 2^{30} = 2^{61}
\\), in `i64`. The divisor \\( 10^D \\) is a compile-time constant.

### C1. Error bound

When \\( y \\) is in range, the converted value \\( y \cdot 2^{-F} \\) satisfies

\\[ \left\lvert y \cdot 2^{-F} - v \right\rvert = 2^{-F} \lvert y - x \rvert
\quad \begin{cases} \lt 2^{-F} & \text{directed modes,} \\\\ \le 2^{-(F+1)} &
\text{nearest modes.} \end{cases} \\]

_Proof._ \\( v = x \cdot 2^{-F} \\) by the definition of \\( x \\), and \\(
\lvert y - x \rvert \\) is bounded by [R3](rounding.md#r3-error-bounds). ∎

The error has the direction of the mode: with `Floor` the binary value is never
above the decimal one, with `Ceil` never below.

### C2. Exact cases

The conversion is exact, for every mode, if and only if \\( 10^D \\) divides \\(
r \cdot 2^F \\). For \\( F \ge D \\) this is \\( 5^D \mid r \\).

_Proof._ \\( \rho(x) = x \\) exactly when \\( x \\) is an integer (R1, R2). ∎

So 0.25, 0.5, 0.75 and every integer convert exactly from `Dec32<2>` to
`Fx32<24>`; 0.01 does not.

### C3. Monotonic

If \\( v_1 \le v_2 \\) then their conversions satisfy the same inequality, in
both the checked (when both are `Some`) and the saturating form.

_Proof._ \\( r \mapsto x \\) is increasing, \\( \rho \\) is monotonic (R4), and
so is the clamp. ∎

### C4. Range

`Fx32<F>` covers \\( [-2^{31-F}, 2^{31-F}) \\). A decimal value outside it
cannot be represented: `checked_to_fx` returns `None`, and `saturating_to_fx`
returns `MIN` or `MAX` on the side of the value.

```rust
use safenum::{Dec32, Fx32, Rounding};

let x = Dec32::<2>::from_raw(1); // 0.01
// 0.01 * 2^24 = 167772.16
assert_eq!(x.checked_to_fx::<24>(Rounding::Floor), Some(Fx32::from_raw(167_772)));
assert_eq!(x.checked_to_fx::<24>(Rounding::Ceil), Some(Fx32::from_raw(167_773)));

// 0.25 is on the binary grid: exact in every mode.
let q = Dec32::<2>::from_raw(25);
assert_eq!(q.checked_to_fx::<24>(Rounding::Floor), Some(Fx32::from_raw(1 << 22)));
assert_eq!(q.checked_to_fx::<24>(Rounding::Ceil), Some(Fx32::from_raw(1 << 22)));

// 128.00 is outside Q8.24.
let big = Dec32::<2>::from_raw(12_800);
assert_eq!(big.checked_to_fx::<24>(Rounding::Floor), None);
assert_eq!(big.saturating_to_fx::<24>(Rounding::Floor), Fx32::MAX);
```

## Binary to decimal

Let \\( v = r \cdot 2^{-F} \\). Now

\\[ x = \frac{r \cdot 10^D}{2^F}, \qquad y = \rho(x), \\]

and `checked_to_dec` returns \\( \operatorname{fit}(y) \\), `saturating_to_dec`
returns \\( \operatorname{sat}(y) \\).

**Intermediate.** \\( \lvert r \cdot 10^D \rvert \le 2^{31} \cdot 10^9 \lt
2^{61} \\). The division by \\( 2^F \\) is a shift.

### C5. Error bound

When \\( y \\) is in range,

\\[ \left\lvert y \cdot 10^{-D} - v \right\rvert \quad \begin{cases} \lt 10^{-D}
& \text{directed modes,} \\\\ \le \tfrac{1}{2} \cdot 10^{-D} & \text{nearest
modes.} \end{cases} \\]

The proof is that of C1 with the roles exchanged. With a nearest mode, \\( y
\cdot 10^{-D} \\) is the correctly rounded \\( D \\)-digit decimal of the binary
value.

### C6. Exact cases

Exact if and only if \\( 2^F \\) divides \\( r \cdot 10^D \\). In particular the
conversion is always exact when \\( D \ge F \\): every binary fraction with \\(
F \\) bits has at most \\( F \\) decimal digits.

### C7. Range

If \\( 10^D \le 2^F \\) the conversion never leaves the range, for any \\( r \\)
and any mode.

_Proof._ Let \\( c = 10^D / 2^F \le 1 \\), so \\( x = c r \\). Then \\(
\min(r, 0) \le x \le \max(r, 0) \\), and both bounds are integers of the `i32`
range. By R1 and R4, \\( \rho(x) \\) lies between them. ∎

If \\( 10^D \gt 2^F \\) the decimal format has the smaller range and large
binary values do not fit. The extreme case is `Fx32<0>` to `Dec32<9>`, where
only the integers from -2 to 2 fit.

The conversion is monotonic, as in C3.

```rust
use safenum::{Dec32, Fx32, Rounding};

let eighth = Fx32::<24>::from_raw(1 << 21); // 0.125: a tie at two digits
assert_eq!(eighth.saturating_to_dec::<2>(Rounding::NearestTiesEven).raw(), 12);
assert_eq!(eighth.saturating_to_dec::<2>(Rounding::NearestTiesAway).raw(), 13);
// With three digits it is exact.
assert_eq!(eighth.checked_to_dec::<3>(Rounding::Floor), Some(Dec32::from_raw(125)));
```

## Printing a binary value

A decimal text of a binary value is the same conversion, and so the same
rounding: \\( y = \rho(r \cdot 10^D / 2^F) \\) written with a point \\( D \\)
digits from the end. For that reason `Fx32` has no `Display` of its own;
`display` takes the number of digits and the mode. It differs from
`checked_to_dec` in one respect: the rounded integer is kept on 64 bits, where
\\( \lvert r \cdot 10^9 \rvert \lt 2^{61} \\) always fits, so it cannot leave a
range. The text is exact when \\( D \ge F \\), because \\( 2^{-F} \\) has
exactly \\( F \\) decimal digits.

```rust
use safenum::{Fx32, Rounding};

let x = Fx32::<16>::from_raw(21_845); // 0.333328247...
assert_eq!(x.display::<4>(Rounding::NearestTiesEven).to_string(), "0.3333");
assert_eq!(x.display::<4>(Rounding::Ceil).to_string(), "0.3334");
// Integers into nine digits: beyond what Dec32<9> holds, still printed.
let big = Fx32::<0>::from_raw(1_000);
assert_eq!(big.checked_to_dec::<9>(Rounding::Floor), None);
assert_eq!(big.display::<9>(Rounding::Floor).to_string(), "1000.000000000");
```

`Fx64::display` is the same on 64 bits, with up to eighteen digits. There the
rounded integer is kept on 128 bits: \\( \lvert r \cdot 10^{18} \rvert \le
2^{63} \cdot 10^{18} \lt 2^{123} \\), within the range of the wide shift.
Writing it splits the magnitude by \\( 10^D \\) with the exact reciprocal
division of [the division page](division.md); the integer part is at most \\(
2^{63} \\) and the fraction is below \\( 10^D \\), so each is written from 64
bits. A value that fits 32 bits has the same rounded integer on both widths,
hence the same text.

```rust
use safenum::{Fx64, Rounding};

let x = Fx64::<32>::from_raw(1_431_655_765); // 0.33333333325572...
assert_eq!(x.display::<12>(Rounding::Floor).to_string(), "0.333333333255");
// Beyond what Dec64<18> holds, still printed.
let ten = Fx64::<0>::from_raw(10);
assert_eq!(ten.checked_to_dec::<18>(Rounding::Floor), None);
assert_eq!(ten.display::<18>(Rounding::Floor).to_string(), "10.000000000000000000");
```

## Summary

| Direction        | Raw computation                  | Error, directed     | Error, nearest                         | Exact when                    | Can leave the range                                   |
| ---------------- | -------------------------------- | ------------------- | -------------------------------------- | ----------------------------- | ----------------------------------------------------- |
| decimal → binary | \\( \rho(r \cdot 2^F / 10^D) \\) | \\( \lt 2^{-F} \\)  | \\( \le 2^{-(F+1)} \\)                 | \\( 10^D \mid r \cdot 2^F \\) | when \\( \lvert v \rvert \\) reaches \\( 2^{31-F} \\) |
| binary → decimal | \\( \rho(r \cdot 10^D / 2^F) \\) | \\( \lt 10^{-D} \\) | \\( \le \tfrac{1}{2} \cdot 10^{-D} \\) | \\( 2^F \mid r \cdot 10^D \\) | only if \\( 10^D \gt 2^F \\)                          |
