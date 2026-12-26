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
- **Error** against the filter computed without rounding, at every sample: at
  most 1 step in a nearest mode, less than 1 step with `Floor` or `Ceil`, less
  than 2 steps with `Trunc`.
- **Constant input**: the output moves towards it, never back or beyond, equals
  it after at most `45 * 2^shift` samples and stays.
- **Cost** per sample: two shifts with rounding, two additions.
- The mode is given once, to `new`, because the rounded output is fed back into
  the state. Two filters compare equal when their states do.

## MovingAverage\<F, N\>

The mean of the last `N` samples, `1 <= N <= 2^30` (checked at compile time).

| Function              | Result                                                     |
| --------------------- | ---------------------------------------------------------- |
| `new()`, `default()`  | an empty window                                            |
| `update(x)`           | replaces the oldest sample once the window is full         |
| `len()`, `is_empty()` | the number of samples held, at most `N`                    |
| `value(mode)`         | `round(sum / len, mode)`; `None` while the window is empty |
| `reset()`             | empties the window, in constant time                       |

- The sum is exact; the value is the correctly rounded mean of the samples held,
  between the smallest and the largest of them.
- `value` returns `None` for an absence, not a failure: there is no `checked_`
  form.
- **Cost**: one subtraction, one addition and the step of an index (a remainder
  by `N`) per sample, one 64-bit division per reading. The window is stored in
  the value, `4 * N` bytes: the type is `Clone` but not `Copy`, and has no
  equality.

## Integrator\<F\>

`dt * (x_1 + ... + x_n)`, with `dt` an `Fx32<G>` of raw value `T`.

| Function               | Result                                                                       | Fails                                                       |
| ---------------------- | ---------------------------------------------------------------------------- | ----------------------------------------------------------- |
| `new(dt, min, max)`    | an integrator at zero                                                        | `None` unless `dt > 0`, `min <= 0 <= max` and one step fits |
| `saturating_update(x)` | adds `x` to the sum, clamped to `ceil(min * 2^G / T)..=floor(max * 2^G / T)` | never                                                       |
| `value(mode)`          | `round(sum * T / 2^G, mode)`                                                 | never                                                       |
| `is_saturated()`       | whether the sum is at one of its limits                                      | never                                                       |
| `reset()`              | sets the sum to zero                                                         | never                                                       |

- The value is the exact integral rounded once, as long as no clamping has
  occurred; it is always within `min..=max`. `|sum * T| <= 2^61`.
- "One step fits" means `max * 2^G >= T` or `min * 2^G <= -T`: otherwise both
  limits of the sum are zero and the integrator could never move.
- When one limit of the sum is zero (`min = 0`, `max = 0`, or a limit smaller
  than one step) the sum is at that limit from the start and whenever it comes
  back to zero, and `is_saturated()` is true there.
- **Cost**: one addition and two comparisons per sample; one multiplication and
  one shift per reading; two 64-bit divisions in `new`.

## LowPass64\<F\>, MovingAverage64\<F, N\>, Integrator64\<F\>

The same three filters on `Fx64<F>` samples, with the same functions and the
same contract; the state is an exact 128-bit integer.

|                                                | 32 bits                | 64 bits                |
| ---------------------------------------------- | ---------------------- | ---------------------- |
| `LowPass64::new`: `None` for a shift above     | 30                     | 62                     |
| State of the low-pass                          | `\|s\| <= 2^61`        | `\|s\| <= 2^125`       |
| A constant input is reached after at most      | `45 * 2^shift` samples | `90 * 2^shift` samples |
| Window of the moving average, `1 <= N <= 2^30` | `4 * N` bytes          | `8 * N` bytes          |
| Step of `Integrator64::new`                    | an `Fx32<G>`           | an `Fx64<G>`           |
| `\|sum * T\|` of the integrator                | `<= 2^61`              | `<= 2^125`             |

- **Same outputs as on 32 bits** for samples, limits and a step that fit 32
  bits.
- **Cost**: the low-pass shifts and adds on 128 bits. The moving average divides
  128 bits by the number of samples through a reciprocal at each reading. The
  integrator multiplies 128 bits by 64 at each reading, and divides twice
  through a reciprocal in `new`.

## Debug

`Debug` of a filter names the type with its format and shows the state as raw
integers, in the form of a struct:
`LowPass<16> { state: 72, shift: 3, mode: Floor }`,
`MovingAverage<24, 3> { window: [-7, 0, 0], sum: -7, len: 1, next: 1 }`,
`Integrator<16> { sum: 0, lo: .., hi: .., step: .., step_bits: 30 }`. The fields
are those of the internal state, which is exact; their names and their number
are not part of the interface.

The 64-bit filters have the same form under their own names:
`LowPass64<32> { state: 72, shift: 3, mode: Floor }`. The 128-bit integers of
their state are written in decimal whatever the flags: the formatting of `i128`
in `core` has a panic path on a 32-bit target, so the crate writes them itself.

## Checked by

- Harnesses `low_pass_stays_between_its_inputs` (every shift, state, sample and
  mode: the output and the next state stay within the bounds),
  `low_pass_approaches_a_constant_input` (shifts 0, 1, 4 and 30, every state:
  the distance to a constant input shrinks, never changes side, and an output
  equal to the input stays), `low_pass_new_total` (every shift, value and mode:
  `None` exactly above 30, the initial state, `reset`),
  `moving_average_window_3` (five samples of any value in a window of three:
  length and the quotient of `div_round` at each sample),
  `integrator_within_limits` (three steps, any limits, sum and sample: limits of
  the sum, range of the value, the quotient of `div_round`), `integrator_total`
  (any step, limits and sample: no panic, `None` exactly in the stated cases).
- Limit: the 45 · 2^shift bound, and the distance to the exact filter over many
  samples, are established by the proofs of the book and by the tests, not by
  Kani. The tests check the bound over the whole range for shifts up to 8, and
  for small distances up to a shift of 16.
- `Debug`: unit test `debug_names_the_format_and_shows_the_state`, in
  `src/filter.rs` and in `src/filter64.rs`; unit test
  `a_wide_integer_is_written_in_decimal` in `src/debug.rs` (the 128-bit state,
  against the formatting of `i128`, at both ends and around `10^19`); the
  panic-freedom check links `{:?}` and `{:#?}` of the six filters.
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
- `compile_fail` doctests: a `MovingAverage` with `N = 0` and with
  `N = 2^30 + 1`. (The largest accepted window, 4 GiB, is not built by a test.)
- The 64-bit filters: harnesses `low_pass64_stays_between_its_inputs` (shifts 0,
  1, 31 and 62, every state, sample and mode),
  `low_pass64_approaches_a_constant_input` (shifts 0, 1, 4 and 62),
  `low_pass64_new_total` (every shift and value), `moving_average64_window_3`
  (five 16-bit samples, alone or moved by `2^40`), `integrator64_within_limits`
  (the step one, any limits, sum and sample), `integrator64_small` (three steps,
  8-bit limits and sample). Limit: the other shifts, wider samples of the moving
  average and wider limits with a step other than one are established by the
  tests. Unit tests in `src/filter64.rs`, of the same names as those of
  `src/filter.rs`, with the shift 62 and the ends of the `i64` range. Oracle
  tests `low_pass64`, `low_pass64_follows_the_exact_filter`,
  `low_pass64_reaches_its_input`, `moving_average64_1`, `_2`, `_5`, `_16`,
  `integrator64_0`, `_10`, `_32`, `_62`, and `filters_narrow` (the outputs of
  the 32-bit filters on 32-bit samples). Grid test `grid_filters64` (every
  shift, every `G`, windows from 1 to 1000). Exhaustive tests
  `filters64_small_samples`, `integrator64_small_cases`. `compile_fail`
  doctests: a `MovingAverage64` with `N = 0` and with `N = 2^30 + 1`.
