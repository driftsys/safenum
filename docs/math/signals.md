# Signals: factor and offset

A value travels on a bus as a raw integer \\( r \\). Its meaning is given by two
decimal numbers, a factor \\( f \ne 0 \\) and an offset \\( o \\):

\\[ v = r \cdot f + o. \\]

The description of the bus writes \\( f \\) and \\( o \\) in decimal (0.75
degree per unit, from -48 degrees), so the value is a decimal too. Choose \\( D
\\) at least as large as the number of fractional digits of both; then \\( f
\\), \\( o \\) and every \\( v \\) are values of `Dec32<D>`, and the whole
chapter is exact integer arithmetic on raw values. Write \\( F = f \cdot 10^D
\\), \\( O = o \cdot 10^D \\) and \\( V = v \cdot 10^D \\) for the raw integers:
\\( V = r F + O \\).

```rust
use safenum::{Dec32, Linear, Rounding};

// An engine temperature: 0.75 degree per unit, from -48 degrees.
let coding = Linear::<2>::new(Dec32::from_raw(75), Dec32::from_raw(-4800)).unwrap();
let t = coding.checked_decode(184).unwrap();
assert_eq!(t.to_string(), "90.00");
assert_eq!(coding.encode(t, Rounding::NearestTiesEven), 184);
// 90.30 is not on the grid of the signal: 184.4 units.
let near = Dec32::<2>::from_raw(9030);
assert_eq!(coding.encode(near, Rounding::Floor), 184);
assert_eq!(coding.encode(near, Rounding::Ceil), 185);
```

## Decoding

`checked_decode` returns \\( r F + O \\) when it lies in the `i32` range, and
`None` otherwise.

**S1 (decoding is exact).** There is no rounding: the result is the value \\( r
f + o \\) itself.

_Proof._ \\( r F + O \\) is an integer, computed in 64 bits. The raw integer is
an `i64`, so the product or the sum can leave 64 bits; the code detects it. In
that case \\( \lvert r F + O \rvert \ge 2^{63} - 2^{31} \\), far outside the
`i32` range, and `None` is the right answer. ∎

**S2 (decoding is strictly monotonic).** If \\( f \gt 0 \\), \\( r_1 \lt r_2 \\)
implies \\( v_1 \lt v_2 \\); if \\( f \lt 0 \\) the order is reversed. In
particular two raw integers never decode to the same value.

_Proof._ \\( V_2 - V_1 = (r_2 - r_1) F \\), an integer of the sign of \\( F \\)
and not zero. ∎

A factor of zero would break S2 and make encoding a division by zero:
`Linear::new` returns `None` for it.

## Encoding

`encode` returns the rounded quotient

\\[ r = \rho\left(\frac{V - O}{F}\right). \\]

It cannot fail: \\( \lvert V - O \rvert \lt 2^{32} \\) is exact in 64 bits, \\(
F \ne 0 \\), and \\( \lvert r \rvert \le \lvert V - O \rvert \lt 2^{32} \\). A
negative \\( F \\) is handled by dividing \\( -(V - O) \\) by \\( -F \\), which
is the same rational.

**S3 (encoding inverts decoding).** For every raw integer whose value fits and
every mode, `encode(decode(r)) = r`.

_Proof._ \\( V - O = r F \\), so the quotient is the integer \\( r \\), and
every mode leaves an integer unchanged ([R1](rounding.md)). ∎

**S4 (decoding an encoded value).** Let \\( r = \\) `encode(v, mode)` and \\( v'
= r f + o \\). Then \\( \lvert v' - v \rvert \lt \lvert f \rvert \\) for a
directed mode and \\( \lvert v' - v \rvert \le \lvert f \rvert / 2 \\) for a
nearest mode, and \\( v' = v \\) exactly when \\( v \\) is on the grid of the
signal, that is when \\( F \\) divides \\( V - O \\). Beside the ends of the
format \\( v' \\) may be outside it: with \\( f = 3 \\) and no digit, the
largest value 2 147 483 647 rounds up to a raw integer worth 2 147 483 649,
which `checked_decode` refuses.

_Proof._ Let \\( q = (V - O) / F \\). Then \\( v' - v = (r - q) f \\), and \\(
\lvert r - q \rvert \\) is below 1 or at most 1/2 by the definition of the
modes. ∎

The mode applies to the quotient, not to the value. With a positive factor
`Floor` gives the largest raw integer whose value does not exceed \\( v \\).
With a negative factor a smaller raw integer is a larger value, so `Floor` gives
a value that is not below \\( v \\): choose `Ceil` to stay below.

## Validity

A raw field usually has a valid range and reserved codes ("not available",
"error"). `SignalDef` holds them with the coding, and `decode` answers with a
`Signal`: `Valid(value)`, `NotAvailable`, `Error` or `OutOfRange`.

The order of the tests is fixed: the "not available" code, then the "error"
code, then the range \\( r_{\min} \le r \le r_{\max} \\), then the decoding
itself, whose `None` (the value does not fit `Dec32<D>`) is reported as
`OutOfRange`. The codes are tested first because they are often outside the
range (254 and 255 for a byte whose values stop at 250), and sometimes inside.

**S5 (what is sent can be read).** `decode` returns `Valid` only for a raw
integer inside the range that is not a reserved code and whose value fits the
format. `checked_encode(v, mode)` returns the rounded raw integer exactly when
`decode` reads it back as `Valid`, and `None` otherwise. So rounding can never
turn a value into "not available" or "error", send it outside the range, or send
a raw integer the same description cannot read.

_Proof._ `checked_encode` passes the rounded raw integer to `decode` and keeps
it only for the answer `Valid`. ∎

```rust
use safenum::{Dec32, Linear, Rounding, Signal, SignalDef};

// One byte: 0.5 km/h per unit, 0..=250 valid, 254 error, 255 absent.
let speed = SignalDef::<1> {
    coding: Linear::new(Dec32::from_raw(5), Dec32::ZERO).unwrap(),
    raw_min: 0,
    raw_max: 250,
    not_available: Some(255),
    error: Some(254),
};
assert_eq!(speed.decode(100), Signal::Valid(Dec32::from_raw(500))); // 50.0
assert_eq!(speed.decode(255), Signal::NotAvailable);
assert_eq!(speed.decode(251), Signal::OutOfRange);
// 125.2 km/h is 250.4 units: sendable rounded down, not rounded up.
let v = Dec32::<1>::from_raw(1252);
assert_eq!(speed.checked_encode(v, Rounding::Floor), Some(250));
assert_eq!(speed.checked_encode(v, Rounding::Ceil), None);
```

## On 64 bits

`Linear64<D>` and `SignalDef64<D>` are the same coding with a factor and an
offset held as `Dec64<D>`, for a signal whose range or resolution leaves 32
bits: an odometer in millimetres, a time stamp in microseconds, an energy
counter. The raw integer is still an `i64`, and what is received is the same
`Signal`. S1 to S5 hold as stated, with these changes of width.

- **Decoding** computes \\( r f + o \\) in 128 bits, where it is exact: \\(
  \lvert r f \rvert \le 2^{126} \\). The result is `None` exactly when it does
  not fit `Dec64<D>`.
- **Encoding can fail.** \\( \lvert v - o \rvert \\) is below \\( 2^{64} \\),
  not below \\( 2^{32} \\): divided by a factor of one or two steps the quotient
  can leave the `i64` that carries a raw integer. The function is therefore
  `checked_encode` and returns an `Option`, where the 32-bit `encode` returns a
  value. It is `None` exactly when the rounded quotient is outside the `i64`
  range; with a factor of three steps or more it never is. S3 reads
  `checked_encode(checked_decode(r), mode) == Some(r)`.
- **The division** is of a 128-bit numerator by a divisor of at most \\( 2^{63}
  \\) known when the program runs: it goes through the reciprocal of
  [Dividing 128 bits by a run-time value](division.md), not through a division
  of 128 bits.
- **A coding and a value of 32 bits** give the same answers through either
  width: the arithmetic is exact, and the rounded quotient is the same integer.

```rust
use safenum::{Dec64, Linear64, Rounding, Signal, SignalDef64};

// An odometer on 40 bits: one millimetre per unit, in metres; all ones
// means "not available".
let odometer = SignalDef64::<3> {
    coding: Linear64::new(Dec64::from_raw(1), Dec64::ZERO).unwrap(),
    raw_min: 0,
    raw_max: (1 << 40) - 2,
    not_available: Some((1 << 40) - 1),
    error: None,
};
// 123 456 789.012 m does not fit Dec32<3>, whose range ends at 2 147 483.647.
let d: Dec64<3> = "123456789.012".parse().unwrap();
assert_eq!(odometer.decode(123_456_789_012), Signal::Valid(d));
assert_eq!(odometer.checked_encode(d, Rounding::Floor), Some(123_456_789_012));
assert_eq!(odometer.decode((1 << 40) - 1), Signal::NotAvailable);
```

## Limits

- The factor and the offset must be decimals with at most nine digits. A factor
  such as 1/3 is not a value of `Dec32`: such a signal needs a rational coding,
  which this version does not have.
- The value must fit `Dec32<D>`: with \\( D \\) digits the range is \\( \pm
  2^{31} / 10^D \\). A signal that needs both many digits and a wide range does
  not fit 32 bits: it takes `Linear64` and `Dec64<D>`, with up to eighteen
  digits and a range of \\( \pm 2^{63} / 10^D \\); see
  [Choosing a format](../guide/choosing.md).
- A raw integer is an `i64`: an unsigned field of 64 bits whose top bit can be
  set is not covered.
- Extracting the raw integer from the bytes of a frame (bit position, length,
  byte order, sign) is not part of this library.
