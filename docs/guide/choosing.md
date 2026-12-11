# Choosing a format

## Decimal: `D` comes from the specification

A decimal quantity has a resolution fixed by whoever defined it: a signal
database, a regulation, a display. Take \\( D \\) from there and check the
range.

| `D` | Step        | Largest value |
| --- | ----------- | ------------- |
| 0   | 1           | 2 147 483 647 |
| 1   | 0.1         | 214 748 364.7 |
| 2   | 0.01        | 21 474 836.47 |
| 3   | 0.001       | 2 147 483.647 |
| 4   | 0.0001      | 214 748.3647  |
| 5   | 0.00001     | 21 474.83647  |
| 6   | 0.000001    | 2 147.483647  |
| 7   | 0.0000001   | 214.7483647   |
| 8   | 0.00000001  | 21.47483647   |
| 9   | 0.000000001 | 2.147483647   |

If the resolution is itself a binary fraction (0.5, 0.25, 0.125) the quantity is
exact in both worlds. A temperature in half degrees is `Dec32<1>` or `Fx32<1>`
with no loss either way.

## Binary: `F` is a budget

Three constraints, in this order.

1. **Range.** The largest magnitude the value can take, including intermediates,
   must be below \\( 2^{31-F} \\).
2. **Round trip.** If the value comes from and returns to `Dec32<D>`, \\( 2^F
   \gt 10^D \\), or \\( 2^F \ge 2 \cdot 10^D \\) with a directed conversion. See
   [The round trip](../math/round-trip.md).
3. **Margin.** Every bit beyond the round-trip minimum halves the error the
   computation contributes. See [Error propagation](../math/errors.md).

| `F` | Name   | Range          | Step         |
| --- | ------ | -------------- | ------------ |
| 0   | Q32.0  | ±2 147 483 648 | 1            |
| 8   | Q24.8  | ±8 388 608     | 0.0039       |
| 12  | Q20.12 | ±524 288       | 0.00024      |
| 16  | Q16.16 | ±32 768        | 0.000015     |
| 20  | Q12.20 | ±2 048         | 0.00000095   |
| 24  | Q8.24  | ±128           | 0.00000006   |
| 30  | Q2.30  | ±2             | 0.0000000009 |

The upper end of each range is one step below the figure shown.

If constraints 1 and 2 cannot both be met, the quantity does not fit a 32-bit
binary format with a lossless round trip. Either accept a bounded loss, keep the
computation in decimal, or use the 64-bit types `Dec64<D>` and `Fx64<F>`
([The 64-bit types](../math/wide.md)): up to 18 digits or 62 bits, for the
arithmetic, the conversions, the square root, the reciprocal and the hypotenuse,
but not for the other mathematical functions, and at the cost of 128-bit
operations ([What an operation costs](cost.md) gives the figures).

## Worked choices

These are illustrations of the method, not recommendations for a particular
vehicle.

**Vehicle speed, 0 to 655.35 km/h in steps of 0.01.** `Dec32<2>`. For filtering
in binary: range needs \\( 2^{31-F} \gt 656 \\), so \\( F \le 21 \\); round trip
needs \\( F \ge 7 \\). `Fx32<16>` gives a range of 32 768 and nine bits of
margin.

**Odometer, 0 to 999 999.9 km in steps of 0.1.** `Dec32<1>` (largest raw value 9
999 999). In binary the range needs \\( F \le 11 \\) and the round trip \\( F
\ge 4 \\): `Fx32<11>`, step 0.0005 km. Sums of distances are better kept in
decimal, where they are exact.

**Fuel level, 0 to 100 % in steps of 0.1.** `Dec32<1>`. `Fx32<24>` covers ±128
with twenty bits of margin.

**A gain between -2 and 2.** No decimal origin: `Fx32<30>` uses every bit.
Multiply it with a signal in another format by naming the result:

```rust
use safenum::{Fx32, Rounding};

let gain = Fx32::<30>::from_raw(3 << 28); // 0.75
let signal = Fx32::<16>::from_raw(100 << 16); // 100.0
let out: Fx32<16> = signal.saturating_mul_to(gain, Rounding::NearestTiesEven);
assert_eq!(out, Fx32::from_raw(75 << 16));
```

## Checked or saturating

| Situation                                                   | Use                              |
| ----------------------------------------------------------- | -------------------------------- |
| An out-of-range result is a fault to be handled             | `checked_`                       |
| The quantity has a physical limit and clamping is the model | `saturating_`                    |
| The result feeds a comparison with a threshold              | either; clamping preserves order |

A `checked_` result that is `None` carries no value: the caller decides what to
substitute. A `saturating_` result is always a value, and nothing records that
the clamp happened. Use it only where a clamped value is a correct thing to act
on.
