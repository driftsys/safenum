# Filters

`LowPass<F>`, `MovingAverage<F, N>` and `Integrator<F>`: three filters on
`Fx32<F>` samples whose state is an exact 64-bit integer. The mathematics is in
[Filters: state without drift](../math/filters.md). Raw values are written `x`
(a sample) and `y` (an output).

## LowPass\<F\>

`Y += (x - Y) / 2^shift`, with the state `s = 2^shift * Y` kept exactly.

| Function                    | Result                                              | Fails                   |
| --------------------------- | --------------------------------------------------- | ----------------------- |
| `new(shift, initial, mode)` | a filter whose output is `initial`                  | `None` for `shift > 30` |
| `value()`                   | `round(s / 2^shift, mode)`                          | never                   |
| `update(x)`                 | sets `s = s - value() + x`, returns the new value   | never                   |
| `reset(value)`              | sets `s = value * 2^shift`; shift and mode are kept | never                   |

- **Range**: every output lies between the smallest and the largest of the
  initial value and the samples received. `|s| <= 2^61`.
- **Error** against the filter computed without rounding: less than 2 steps in a
  directed mode, at most 1 step in a nearest mode, at every sample.
- **Constant input**: the output moves towards it, never back or beyond, equals
  it after at most `47 * 2^shift` samples and stays.
- **Cost** per sample: two shifts with rounding, two additions.

## MovingAverage\<F, N\>

The mean of the last `N` samples, `1 <= N <= 2^30` (checked at compile time).

| Function              | Result                                                     |
| --------------------- | ---------------------------------------------------------- |
| `new()`, `default()`  | an empty window                                            |
| `update(x)`           | replaces the oldest sample once the window is full         |
| `len()`, `is_empty()` | the number of samples held, at most `N`                    |
| `value(mode)`         | `round(sum / len, mode)`; `None` while the window is empty |
| `reset()`             | empties the window                                         |

- The sum is exact; the value is the correctly rounded mean of the samples held,
  between the smallest and the largest of them.
- **Cost**: one subtraction and one addition per sample, one 64-bit division per
  reading; the window takes `4 * N` bytes.

## Integrator\<F\>

`dt * (x_1 + ... + x_n)`, with `dt` an `Fx32<G>` of raw value `T`.

| Function            | Result                                                                       | Fails                                        |
| ------------------- | ---------------------------------------------------------------------------- | -------------------------------------------- |
| `new(dt, min, max)` | an integrator at zero                                                        | `None` unless `dt > 0` and `min <= 0 <= max` |
| `update(x)`         | adds `x` to the sum, clamped to `ceil(min * 2^G / T)..=floor(max * 2^G / T)` | never                                        |
| `value(mode)`       | `round(sum * T / 2^G, mode)`                                                 | never                                        |
| `is_saturated()`    | whether the sum is at one of its limits                                      | never                                        |
| `reset()`           | sets the sum to zero                                                         | never                                        |

- The value is the exact integral rounded once, as long as no clamping has
  occurred; it is always within `min..=max`. `|sum * T| <= 2^61`.
- With `min = 0` or `max = 0` the sum is at a limit from the start, and
  `is_saturated()` is true.
- **Cost**: one addition and two comparisons per sample; one multiplication and
  one shift per reading; two 64-bit divisions in `new`.

## Checked by

- Harnesses `low_pass_stays_between_its_inputs` (every shift, state, sample and
  mode: the output and the next state stay within the bounds),
  `low_pass_approaches_a_constant_input` (every shift and state: the distance to
  a constant input shrinks, never changes side, and an output equal to the input
  stays), `moving_average_window_3` (five samples of any value in a window of
  three: length and rounded mean at each sample), `integrator_within_limits`
  (three steps, any limits, sum and sample: limits of the sum, range and
  rounding of the value), `integrator_total` (any step, limits and sample: no
  panic, `None` exactly in the stated cases).
- Limit: the 47 · 2^shift bound, and the distance to the exact filter over many
  samples, are established by the proofs of the book and by the tests, not by
  Kani.
- Unit tests in `src/filter.rs`: `low_pass_shift_range`,
  `low_pass_step_response` (one row per mode, both directions),
  `low_pass_reaches_a_constant_input_and_stays`,
  `low_pass_stays_between_its_inputs`, `low_pass_reset`,
  `moving_average_rounds_the_exact_mean` (one column per mode),
  `moving_average_window`, `moving_average_extremes`,
  `integrator_needs_a_step_and_limits_around_zero`,
  `integrator_rounds_once_when_read` (one column per mode),
  `integrator_stops_at_its_limits`, `integrator_extremes`.
- Oracle tests `low_pass`, `low_pass_follows_the_exact_filter`,
  `low_pass_reaches_its_input`, `moving_average_1`, `_2`, `_5`, `_16`,
  `integrator_0`, `_10`, `_16`, `_30`.
- Grid test `grid_filters` (every shift, every `G`, windows from 1 to 4096).
- Exhaustive tests `low_pass_small_steps`, `low_pass_small_sequences`,
  `moving_average_small_windows`, `integrator_small_cases`.
- `compile_fail` doctest: a `MovingAverage` with `N = 0`.
