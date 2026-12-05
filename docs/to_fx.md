# Dec32\<D\>::to_fx::\<F\>

`fn to_fx<const F: u32>(self, mode: Rounding) -> Fx32<F>`

- **Domain**: any `raw: i32`; `D <= 9` and `F <= 30`, both enforced at build
  time.
- **Result**: `raw' = sat(round(raw * 2^F / 10^D, mode))`.
- **Saturation**: when the value is outside the `Fx32<F>` range, the result is
  `Fx32::MIN` or `Fx32::MAX` on the side of the input's sign.
- **Error when not saturated**, in units of the value: `Floor` and `Trunc` less
  than `2^-F`; nearest modes at most `2^-(F+1)`.
- **Monotonic**: `a <= b` implies `a.to_fx(m) <= b.to_fx(m)`.
- **Intermediates**: `|raw << F| <= 2^61` and `10^D <= 10^9`, all in `i64`.

## Working pair: Dec32\<2\> to Fx32\<24\>

- Range of `Fx32<24>` is `[-128, 128)`, so `Dec32<2>` saturates for
  `raw >= 12800` and `raw < -12800`.
- One decimal step is `2^24 / 100 = 167772.16` raw units, so the round trip
  `Dec32<2> -> Fx32<24> -> Dec32<2>` with nearest rounding is the identity on
  the non-saturating range. This is what justifies `F = 24`.

## Checked by

- Harnesses `dec2_to_fx24_bound` (no panic, saturation, error bound per mode),
  `dec2_to_fx24_monotonic`, `dec2_fx24_roundtrip`.
- Unit tests `to_fx_known_values`, `to_fx_saturates` in `src/dec.rs`.
- Tests `to_fx` and `to_fx_monotonic` (five `D`/`F` pairs including the extremes
  `0/0` and `9/30`), `dec2_fx24_roundtrip_identity` (every value),
  `dec1_to_fx8_window`.
