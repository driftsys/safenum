# Linear interpolation

Two operations interpolate between known values: `checked_lerp` between two ends
with a weight, and `checked_interp` in a table of points. Both are algebraic in
the sense of the [precision contract](functions.md): the result is the exact
interpolated value, rounded once.

## Between two ends

Let \\( a \\) and \\( b \\) be the raw integers of the two ends, in the same
format, and let the weight be \\( t = n / d \\), where \\( n \\) is its raw
integer and \\( d \\) the scale of its own format (\\( 2^T \\) or \\( 10^T \\)).
For \\( 0 \le n \le d \\), `a.checked_lerp(b, t, mode)` returns the raw integer

\\[ r = \operatorname{round}_m \left( a + \frac{(b - a) n}{d} \right). \\]

For a weight outside \\( [0, 1] \\) it returns `None`.

```rust
use safenum::{Dec32, Rounding};

let low: Dec32<1> = "10.0".parse().unwrap();
let high: Dec32<1> = "20.0".parse().unwrap();
let t: Dec32<2> = "0.25".parse().unwrap();
let x = low.checked_lerp(high, t, Rounding::NearestTiesEven).unwrap();
assert_eq!(x.to_string(), "12.5");
```

Properties, for every mode:

- **Ends are exact.** \\( t = 0 \\) gives \\( a \\) and \\( t = 1 \\) gives \\(
  b \\).
- **It cannot overflow.** The exact value lies between \\( a \\) and \\( b \\),
  both representable, and so does its rounding. This is why the weight is
  restricted to \\( [0, 1] \\): there is no extrapolation.
- **It is monotonic in the weight.** The exact value moves from \\( a \\)
  towards \\( b \\) as \\( t \\) grows, and rounding preserves order.
- **The mode applies to the value.** `Floor` gives the largest representable
  value not above the exact one, whether the slope rises or falls. It is not a
  rounding of the step \\( (b - a) t \\) towards \\( a \\).

## Why one rounding is enough

The exact value is \\( a + p / d \\) with \\( p = (b - a) n \\), an integer. The
kernel writes the value as

\\[ a + \frac{p}{d} = B + \frac{\rho}{d}, \qquad 0 \le \rho < d, \\]

with \\( B \\) an integer: \\( B \\) is the floor of the value and \\( \rho / d
\\) its fractional part. The rounding is decided from \\( \rho \\) and \\( B \\)
together, never from the step alone:

- the value is exact when \\( \rho = 0 \\), and every mode returns \\( B \\);
- otherwise `Floor` returns \\( B \\), `Ceil` returns \\( B + 1 \\), and `Trunc`
  returns \\( B + 1 \\) exactly when \\( B < 0 \\) (the value is then negative);
- a nearest mode returns \\( B + 1 \\) when \\( 2 \rho > d \\) and \\( B \\)
  when \\( 2 \rho < d \\);
- on a tie, \\( 2 \rho = d \\): away from zero is \\( B + 1 \\) when \\( B \ge 0
  \\), to even is \\( B + 1 \\) when \\( B \\) is odd, and upwards always takes
  the upper neighbour.

A tie can occur here, unlike for the square root.

The product is formed on magnitudes. \\( \lvert b - a \rvert \le 2^{32} - 1 \\)
and \\( n \le d \le 2^{32} - 1 \\), so \\( \lvert p \rvert < 2^{64} \\): it fits
an unsigned 64-bit integer, and a signed one would not be enough. With \\(
\lvert p \rvert = q d + \sigma \\), \\( 0 \le \sigma < d \\):

- rising slope: \\( B = a + q \\) and \\( \rho = \sigma \\);
- falling slope with \\( \sigma = 0 \\): \\( B = a - q \\) and \\( \rho = 0 \\);
- falling slope with \\( \sigma > 0 \\): \\( B = a - q - 1 \\) and \\( \rho =
  d - \sigma \\).

## In a table

A table is a list of points \\( x_0 < x_1 < \dots < x_{k-1} \\) in one format
and a list of values \\( y_0, \dots, y_{k-1} \\) in another. It defines the
piecewise-linear function through the points. For \\( x_i \le x \le x_{i+1} \\),

\\[ y = y_i + (y_{i+1} - y_i) \frac{x - x_i}{x_{i+1} - x_i}, \\]

and `x.checked_interp(&xs, &ys, mode)` returns this value rounded once. The
weight is a ratio of two raw differences in the same format: the scale cancels,
so the weight is exact and is never itself rounded. This is the formula of the
previous section with \\( n = x - x_i \\) and \\( d = x_{i+1} - x_i \\).

```rust
use safenum::{Dec32, Rounding};

// Temperature (one digit) to a correction factor (three digits).
let temp: [Dec32<1>; 3] = ["-40.0", "20.0", "120.0"].map(|s| s.parse().unwrap());
let gain: [Dec32<3>; 3] = ["0.900", "1.000", "1.250"].map(|s| s.parse().unwrap());

let t: Dec32<1> = "70.0".parse().unwrap();
let g = t.checked_interp(&temp, &gain, Rounding::NearestTiesEven).unwrap();
assert_eq!(g.to_string(), "1.125");

let too_hot: Dec32<1> = "120.1".parse().unwrap();
assert_eq!(too_hot.checked_interp(&temp, &gain, Rounding::Floor), None);
```

Properties:

- **The table's points are exact.** At \\( x = x_i \\) the result is \\( y_i
  \\), from either adjacent segment: the function is continuous.
- **No extrapolation.** Outside \\( [x_0, x_{k-1}] \\) the result is `None`. To
  hold the end values instead, clamp \\( x \\) to that interval first.
- **Order is kept.** If the values \\( y_i \\) increase, the result does not
  decrease when \\( x \\) grows.
- **`None` also for a malformed table**: empty, or two lists of different
  lengths.

The segment is found by bisection on the index: the last index \\( i \\) with
\\( x_i \le x \\) is built one binary digit at a time from the top, so the
number of steps is \\( \lfloor \log_2 k \rfloor + 1 \\) for \\( k \\) points,
whatever \\( x \\). If \\( x = x_i \\) the table value \\( y_i \\) is returned.
Otherwise the index \\( i + 1 \\) exists and is one the search compared and
rejected, so \\( x_i < x < x_{i+1} \\) whenever a segment is used, whatever the
order of the points. A table that is not increasing is a caller's error, but it
cannot cause a panic, an out-of-bounds access or a division by zero: the result
is then an interpolation between two adjacent entries whose points bracket \\( x
\\). With repeated points in an otherwise increasing table, the last of the
equal points gives the value at that abscissa.

## Error

| Mode                     | Error of the result, against the piecewise-linear function |
| ------------------------ | ---------------------------------------------------------- |
| nearest                  | at most half a step of the result format                   |
| `Floor`, `Trunc`, `Ceil` | strictly less than one step, on the side the mode defines  |

This is the error of the arithmetic. If the table samples a function \\( f \\)
with a continuous second derivative, two more terms separate the result from \\(
f(x) \\), and both belong to the table:

- **The chord.** Between two points a distance \\( h \\) apart, the straight
  line differs from \\( f \\) by at most \\( \tfrac{h^2}{8} \max \lvert f''
  \rvert \\), the maximum being taken over that segment.
- **The samples.** The stored values \\( y_i \\) are themselves rounded: the
  line through them is off by at most the largest \\( \lvert y_i - f(x_i) \rvert
  \\), half a step if the table was rounded to nearest.

They are the caller's to bound, by choosing the spacing of the points and the
format of the values.

## Cost

One 64-bit multiplication and one 64-bit division with remainder, plus the
bisection for a table. An abscissa that is a point of the table costs neither.
For `checked_lerp` the divisor is a constant of the weight format.

## Checked by

- Unit tests `interp_round_table` (`src/convert.rs`), `lerp_known_values` and
  `interp_known_values` (`src/fx.rs`, `src/dec.rs`).
- Oracle tests `lerp_*` (five format combinations per type, with the weights
  outside the interval), `fx_interp`, `dec_interp` (random increasing tables of
  up to eight points) and `interp_never_panics` (arbitrary slices).
- Grid tests `grid_lerp` (50 binary and 30 decimal format pairs, with
  monotonicity in the weight) and `grid_interp`.
- Exhaustive tests `lerp_small_window` and `interp_small_tables`.
- Kani harnesses `interp_round_spec_8` (the definition of each mode, 8-bit
  ends), `lerp_total` (every 32-bit input: no panic, `None` exactly outside the
  interval, result between the ends) and `interp_total` (every table of up to
  four entries, sorted or not: no panic, no out-of-bounds access).
