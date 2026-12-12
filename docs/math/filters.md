# Filters: state without drift

A filter keeps a state from one sample to the next. A rounding error made at
each sample can then accumulate, or the filter can stop moving before it has
arrived. The three filters of this chapter keep their state **exactly**, as a
64-bit integer, and round only the value that is read. Their errors are bounded
at every sample, whatever the number of samples.

All three work on raw values of one format `Fx32<F>`. The format does not enter
the arithmetic: a mean or a filtered value of raw integers is the raw integer of
the mean or of the filtered value. Throughout, \\( \rho \\) is the rounding of
the chosen mode, and a _step_ is one unit of the raw value.

## The low-pass filter

The first-order low-pass filter with coefficient \\( 2^{-k} \\) is

\\[ Y_n = Y_{n-1} + \frac{x_n - Y_{n-1}}{2^k}, \qquad Y_0 = y_0. \\]

After a step of the input it covers \\( 1 - 1/e \\) of the distance in about \\(
2^k \\) samples.

The obvious integer form, `y += (x - y) >> k`, is wrong in a way that matters.
From below, as soon as \\( x - y \lt 2^k \\) the shifted difference is zero and
the output stops up to \\( 2^k - 1 \\) steps short of its input, for ever. From
above the shift rounds down to minus one and the output walks one step per
sample until it arrives: the response depends on the direction.

`LowPass` keeps instead the integer \\( s \\), which stands for \\( 2^k \\)
times the filtered value:

\\[ s_0 = 2^k y_0, \qquad y_n = \rho\left(\frac{s_n}{2^k}\right), \qquad s_n =
s_{n-1} - y_{n-1} + x_n. \\]

The rounding error of the output is not lost: it stays in \\( s \\) and is fed
back at the next sample.

```rust
use safenum::{Fx32, LowPass, Rounding};

// A quarter of the distance at each sample, from 0 towards 100.
let mut filter = LowPass::<8>::new(2, Fx32::ZERO, Rounding::NearestTiesEven).unwrap();
let x = Fx32::<8>::from_raw(100);
let out: Vec<i32> = (0..6).map(|_| filter.update(x).raw()).collect();
assert_eq!(out, [25, 44, 58, 68, 76, 82]);
// It arrives, exactly, and stays.
let last = (0..40).map(|_| filter.update(x).raw()).last();
assert_eq!(last, Some(100));
```

**F1 (the output stays between its inputs).** Let \\( m \\) and \\( M \\) be the
smallest and the largest of \\( y_0, x_1, \dots, x_n \\). Then \\( m \le y_n \le
M \\), for every mode. In particular there is no overshoot and no overflow: \\(
\lvert s \rvert \le 2^{31 + k} \le 2^{61} \\).

_Proof._ By induction on the statement \\( 2^k m \le s \le 2^k M \\), true for
\\( s_0 \\). It gives \\( m \le y \le M \\), since a rounding is monotonic and
leaves integers unchanged ([R1, R2](rounding.md)). Write \\( t = s / 2^k \le M
\\). If \\( y \ge t \\) then \\( s - y \le (2^k - 1) t \le (2^k - 1) M \\). If
\\( y \lt t \\), then \\( t \\) is not an integer and \\( y = \lfloor t \rfloor
= j \\) with \\( j + 1 \le M \\); the fractional part of \\( t \\) is a multiple
of \\( 2^{-k} \\), at most \\( 1 - 2^{-k} \\), so \\( s - y = (2^k - 1) j + 2^k
(t - j) \le (2^k - 1)(j + 1) \le (2^k - 1) M \\). In both cases \\( s - y + x
\le (2^k - 1) M + M = 2^k M \\). The lower bound is symmetric. ∎

**F2 (it follows the exact filter).** For every \\( n \\), \\( \lvert y_n - Y_n
\rvert \\) is at most 1 step in a nearest mode, less than 1 step with `Floor` or
`Ceil`, and less than 2 steps with `Trunc`. The bound does not grow with \\( n
\\).

_Proof._ Let \\( S_n = s_n / 2^k \\) and \\( \delta_n = S_n - y_n \\), the
rounding error of the output: \\( \lvert \delta \rvert \lt 1 \\), or \\( \le 1/2
\\) in a nearest mode. Then

\\[ S_n = S_{n-1} + \frac{x_n - y_{n-1}}{2^k} = S_{n-1} + \frac{x_n -
S_{n-1}}{2^k} + \frac{\delta_{n-1}}{2^k}, \\]

so the difference \\( d_n = S_n - Y_n \\) satisfies \\( d_n = (1 - 2^{-k})
d_{n-1} + 2^{-k} \delta_{n-1} \\), with \\( d_0 = 0 \\): a weighted mean of the
previous difference and of a rounding error. By induction \\( \lvert d_n \rvert
\\) is below 1, or at most 1/2. The output adds its own rounding, \\( y_n - Y_n
= d_n - \delta_n \\): at most \\( 1/2 + 1/2 \\) in a nearest mode, less than \\(
1 + 1 \\) in general. With `Floor` every \\( \delta \\) is in \\( [0, 1) \\), so
\\( d_n \\) is too, and the difference of two numbers of \\( [0, 1) \\) is below
1 in magnitude; `Ceil` is the mirror case. With `Trunc` the sign of \\( \delta
\\) follows the sign of the state and can change. ∎

**F3 (a constant input is reached).** If \\( x_n = x \\) for every \\( n \\),
the output moves towards \\( x \\) without ever moving back or passing it,
equals \\( x \\) after at most \\( 45 \cdot 2^k \\) samples, and then stays.

_Proof._ Let \\( e = s - 2^k x \\), and suppose \\( e \gt 0 \\) (the other side
is symmetric). Then \\( t = x + e / 2^k \\) and \\( x \le y \le x + \lceil e /
2^k \rceil \le x + e \\), so \\( e' = e - (y - x) \\) satisfies \\( 0 \le e' \le
e \\): the state, and with it the output, moves towards the input and not
beyond. If \\( y = x \\) the state does not change any more. Otherwise \\( e \\)
decreases by \\( y - x \ge 1 \\).

While \\( e \ge 2^{k+1} \\), \\( y - x \ge \lfloor e / 2^k \rfloor \ge e /
2^{k+1} \\), so \\( e \\) is multiplied by at most \\( 1 - 2^{-(k+1)} \\) at
each sample; from at most \\( 2^{32+k} \\) it is below \\( 2^{k+1} \\) after \\(
2^{k+1} \cdot 31 \ln 2 \lt 43 \cdot 2^k \\) samples. From there it decreases by
at least one per sample until \\( y = x \\): fewer than \\( 2^{k+1} \\) samples.
∎

The last step can be slow. The exact filter never reaches its input; a mode that
rounds towards the input (`Floor` from above) shows \\( x \\) as soon as the
state \\( s / 2^k \\) is within one step of it, and a mode that rounds away from
it (`Ceil` from above) shows \\( x + 1 \\) for up to \\( 2^k \\) more samples. A
nearest mode is in between. All of them respect F2.

The shift is at most 30, so that \\( \lvert s \rvert \le 2^{61} \\) for every
32-bit sample; `LowPass::new` returns `None` beyond. A shift of zero is no
filter: the output is the last sample.

## The moving average

`MovingAverage<F, N>` keeps the last \\( N \\) samples and their sum, and
returns the mean of the samples it holds:

\\[ y = \rho\left(\frac{x_{n-c+1} + \dots + x_n}{c}\right), \qquad c = \min(n,
N). \\]

Each sample costs one subtraction, one addition and the step of an index,
whatever \\( N \\); the division is done when the value is read.

**F4 (the mean is exact, then rounded once).** The sum is the exact sum of the
window: it is updated by integers, never by rounded values, so no error
accumulates however long the filter runs. The value is the correctly rounded
mean: within one step of it in a directed mode, half a step in a nearest mode,
and between the smallest and the largest sample of the window.

_Proof._ \\( \lvert \text{sum} \rvert \le N \cdot 2^{31} \le 2^{61} \\) for \\(
N \le 2^{30} \\), which is checked at compile time: the sum is exact in 64 bits.
A mean lies between its extreme terms, which are integers, and a rounding is
monotonic and leaves integers unchanged. ∎

Before any sample there is no mean: `value` returns `None`, which is an absence
and not a failure. Until the window is full the divisor is the number of samples
received, so the first values are true means and not means with zeros.

```rust
use safenum::{Fx32, MovingAverage, Rounding};

let mut mean = MovingAverage::<8, 4>::new();
assert_eq!(mean.value(Rounding::Floor), None);
for raw in [10, 11, 13] {
    mean.update(Fx32::from_raw(raw));
}
// 34 / 3 = 11.33...
assert_eq!(mean.value(Rounding::Floor).unwrap().raw(), 11);
assert_eq!(mean.value(Rounding::Ceil).unwrap().raw(), 12);
for raw in [14, 20] {
    mean.update(Fx32::from_raw(raw));
}
// The last four: (11 + 13 + 14 + 20) / 4 = 14.5
assert_eq!(mean.value(Rounding::NearestTiesEven).unwrap().raw(), 14);
```

## The integrator

`Integrator` computes \\( I_n = \Delta t \cdot (x_1 + \dots + x_n) \\) for a
fixed step \\( \Delta t \gt 0 \\), given as an `Fx32<G>` of raw value \\( T \\):
\\( \Delta t = T / 2^G \\). It keeps the integer sum \\( \sigma \\) of the raw
samples and multiplies when the value is read:

\\[ y = \rho\left(\frac{\sigma T}{2^G}\right). \\]

Multiplying each sample by \\( \Delta t \\) and adding the rounded products
would add one rounding error per sample; with a small step the products can even
all round to zero. Here there is one rounding, at the reading.

```rust
use safenum::{Fx32, Integrator, Rounding};

// A step of 1/1024 s, limits -50 and 50 (raw, any format).
let dt = Fx32::<10>::from_raw(1);
let mut integral = Integrator::<0>::new(dt, Fx32::from_raw(-50), Fx32::from_raw(50)).unwrap();
// Each product 3 / 1024 would round to zero; the sum does not.
for _ in 0..2048 {
    integral.saturating_update(Fx32::from_raw(3));
}
assert_eq!(integral.value(Rounding::Floor).raw(), 6);
// It stops at the limit, and leaves it at the first sample of the other sign.
for _ in 0..100_000 {
    integral.saturating_update(Fx32::from_raw(1000));
}
assert_eq!(integral.value(Rounding::Floor).raw(), 50);
assert!(integral.is_saturated());
integral.saturating_update(Fx32::from_raw(-1024));
assert_eq!(integral.value(Rounding::Floor).raw(), 49);
```

**The limits.** An integrator without limits overflows, and one that is clamped
only when read keeps accumulating beyond the limit and takes as long to come
back (wind-up). `Integrator::new` takes the limits \\( m \le 0 \le M \\) of the
value and derives the limits of the sum,

\\[ \sigma_{\min} = \left\lceil \frac{2^G m}{T} \right\rceil, \qquad
\sigma_{\max} = \left\lfloor \frac{2^G M}{T} \right\rfloor, \\]

the extreme sums whose integral is inside \\( [m, M] \\). Each update clamps the
sum to them, hence its name, `saturating_update`. If both are zero, no sample of
one step fits on either side and the integrator could never leave zero: `new`
returns `None`.

**F5 (the integral is exact up to one rounding, inside its limits).** As long as
no clamping has occurred, the value read is \\( \rho(I_n) \\), the exact
integral rounded once. In every case \\( m \le y \le M \\), nothing overflows,
and a sum held at a limit leaves it at the first sample of the opposite sign.

_Proof._ The sum is exact. \\( \sigma_{\min} T \ge 2^G m \\) and \\(
\sigma_{\max} T \le 2^G M \\) by the definitions of the ceiling and of the
floor, so \\( m \le \sigma T / 2^G \le M \\) and the rounding, monotonic, keeps
the value between the integers \\( m \\) and \\( M \\). For the sizes: \\(
\lvert \sigma T \rvert \le 2^G \cdot 2^{31} \le 2^{61} \\), \\( \lvert \sigma
\rvert \le 2^{61} \\) since \\( T \ge 1 \\), and a sample adds at most \\(
2^{31} \\) before the clamping. The limits of the sum are of opposite signs or
zero because \\( m \le 0 \le M \\), and not both zero; `new` returns `None`
otherwise, and for a step that is not positive. A sum at one limit is therefore
not at the other, and a sample of the opposite sign moves it. ∎

The limits are those of the sum, so the value at a limit is the largest multiple
of \\( \Delta t \\) inside it, rounded: with \\( \Delta t = 0.75 \\) and \\( M =
10 \\) the sum stops at 13: the integral is 9.75, and the value read is 9 or 10
by the mode.

The integral is in the format of the samples: the unit of \\( \Delta t \\) is
not tracked. Integrating a speed in m/s with a step in seconds gives metres in
the same `Fx32<F>`.

## On 64 bits

`LowPass64<F>`, `MovingAverage64<F, N>` and `Integrator64<F>` are the same three
filters on `Fx64<F>` samples, with the state held exactly as a 128-bit integer.
F1 to F5 hold as stated; only the sizes change.

|                                                    | 32 bits                            | 64 bits                             |
| -------------------------------------------------- | ---------------------------------- | ----------------------------------- |
| Largest shift of the low-pass                      | 30                                 | 62                                  |
| State of the low-pass                              | \\( \lvert s \rvert \le 2^{61} \\) | \\( \lvert s \rvert \le 2^{125} \\) |
| Samples to reach a constant input (F3)             | \\( 45 \cdot 2^k \\)               | \\( 90 \cdot 2^k \\)                |
| Sum of the moving average, \\( N \le 2^{30} \\)    | \\( \le 2^{61} \\)                 | \\( \le 2^{93} \\)                  |
| Window of the moving average                       | \\( 4N \\) bytes                   | \\( 8N \\) bytes                    |
| Step of the integrator                             | `Fx32<G>`                          | `Fx64<G>`                           |
| Sum of the integrator, and its product by the step | \\( \le 2^{61} \\)                 | \\( \le 2^{125} \\)                 |

- **F1 and F2** do not depend on the width: the proofs use that a rounding is
  monotonic and leaves integers unchanged, and that the fraction of \\( s / 2^k
  \\) is a multiple of \\( 2^{-k} \\). With \\( k \le 62 \\) and samples of 64
  bits, \\( \lvert s \rvert \le 2^{63 + k} \le 2^{125} \\).
- **F3**: the distance \\( e \\) starts from at most \\( 2^{64 + k} \\) and is
  below \\( 2^{k+1} \\) after \\( 2^{k+1} \cdot 63 \ln 2 \lt 88 \cdot 2^k \\)
  samples, then decreases by at least one per sample for fewer than \\( 2^{k+1}
  \\) samples: at most \\( 90 \cdot 2^k \\).
- **F4**: the mean divides a sum of up to 94 bits by the number of samples held,
  at most \\( 2^{30} \\) and known when the program runs: one reciprocal and a
  division of 128 bits by 64
  ([Dividing 128 bits by a run-time value](division.md)).
- **F5**: the limits of the sum are two such divisions, made once in `new`, with
  \\( \lvert 2^G m \rvert \le 2^{125} \\). Reading the value is one product of
  the 128-bit sum by the 64-bit step, at most \\( 2^{125} \\), and a shift.
- **Samples of 32 bits** give the same outputs through either width, for the
  three filters: the states are the same integers.

```rust
use safenum::{Fx64, LowPass64, Rounding};

// A position in Q32.32, beyond what Fx32 holds, filtered with 1/16.
let mut filter = LowPass64::<32>::new(4, Fx64::ZERO, Rounding::NearestTiesEven).unwrap();
let x = Fx64::<32>::checked_from_int(1_000_000).unwrap();
let first = filter.update(x);
assert_eq!(first, Fx64::checked_from_int(62_500).unwrap());
// It arrives, exactly, and stays.
let last = (0..2000).map(|_| filter.update(x)).last();
assert_eq!(last, Some(x));
```

## Limits

- The filters hold one format. Filtering a decimal quantity means converting it
  first ([Conversions](conversions.md)) or working on the raw integers of the
  `Dec32`, which the same proofs cover since the format does not enter the
  arithmetic; the library offers the types for `Fx32` and `Fx64` only.
- The low-pass coefficient is a power of two. Another coefficient needs a
  multiplication at each sample and a wider state.
- The moving average stores its window in the value itself, \\( 4N \\) bytes
  (\\( 8N \\) on 64 bits); the type is not `Copy`.
- F3 bounds the number of samples, not the time: nothing here is constant-time.
