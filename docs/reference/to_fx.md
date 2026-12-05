# Dec32\<D\> to Fx32\<F\>

`fn saturating_to_fx<const F: u32>(self, mode: Rounding) -> Fx32<F>`

`fn checked_to_fx<const F: u32>(self, mode: Rounding) -> Option<Fx32<F>>`

- **Domain**: any `raw: i32`; `D <= 9` and `F <= 30`, both enforced at build
  time.
- **Result**: with `y = round(raw * 2^F / 10^D, mode)`, `saturating_to_fx`
  returns `sat(y)` and `checked_to_fx` returns `fit(y)`.
- **Saturation**: when `y` is outside the `Fx32<F>` range, `saturating_to_fx`
  gives `Fx32::MIN` or `Fx32::MAX` on the side of the input's sign, and
  `checked_to_fx` gives `None`.
- **Error when in range**, in units of the value: directed modes less than
  `2^-F`; nearest modes at most `2^-(F+1)`.
- **Monotonic**: `a <= b` implies
  `a.saturating_to_fx(m) <= b.saturating_to_fx(m)`.
- **Intermediates**: `|raw << F| <= 2^61` and `10^D <= 10^9`, all in `i64`.

## Round trip

`Dec32<D> -> Fx32<F> -> Dec32<D>` returns the starting value, wherever the way
there is in range, when the way back rounds to nearest and

- `10^D < 2^F`, if the way there rounds to nearest, or
- `2 * 10^D <= 2^F`, if the way there uses a directed mode.

`D = 0` is exact in both directions for every `F`. The first condition cannot be
weakened: for `10^D > 2^F` two decimals share a binary value. Below the second,
a directed way there can lose a step: `Dec32<2>` 0.03 through `Fx32<7>` with
`Floor` comes back as 0.02.

## Working pair: Dec32\<2\> to Fx32\<24\>

- Range of `Fx32<24>` is `[-128, 128)`, so `Dec32<2>` saturates for
  `raw >= 12800` and `raw < -12800`.
- One decimal step is `2^24 / 100 = 167772.16` raw units, so both round-trip
  conditions hold with a wide margin. If the way back uses a directed mode, the
  result is at most one decimal step off.

## Checked by

- Harnesses `dec2_to_fx24_bound` (no panic, saturation, error bound per mode),
  `dec2_to_fx24_monotonic`, `dec2_fx24_roundtrip` (all thirty-six mode pairs),
  `dec2_checked_to_fx24` (`Some` exactly in range, equal to the saturating
  form).
- Unit tests `to_fx_known_values`, `to_fx_saturates`, `checked_to_fx_range`,
  `ceil_and_ties_up` in `src/dec.rs`.
- Oracle tests `to_fx`, `checked_to_fx` and `to_fx_monotonic` (five `D`/`F`
  pairs).
- Grid tests `grid_to_fx` (7 values of `D` by 9 of `F`, with the error bound,
  saturation direction and monotonicity asserted on every sample, both forms),
  `grid_roundtrip_all_formats` (the round-trip conditions on all 310 pairs),
  `grid_roundtrip_needs_the_condition`, `grid_roundtrip_from_binary` (the mirror
  statement, starting from binary).
- Exhaustive tests `dec2_fx24_roundtrip` (every non-saturating value, every mode
  pair), `dec1_to_fx8_window`.
- `compile_fail` doctests: `saturating_to_fx::<31>` and `checked_to_fx::<31>` do
  not compile.
