# Fx32\<F\>::to_dec::\<D\>

`fn to_dec<const D: u32>(self, mode: Rounding) -> Dec32<D>`

- **Domain**: any `raw: i32`; `F <= 30` and `D <= 9`, both enforced at build
  time.
- **Result**: `raw' = sat(round(raw * 10^D / 2^F, mode))`.
- **Saturation**: possible only when `10^D > 2^F`; the result is then
  `Dec32::MIN` or `Dec32::MAX` on the side of the input's sign.
- **Error when not saturated**, in units of the value: `Floor` and `Trunc` less
  than `10^-D`; nearest modes at most `0.5 * 10^-D`.
- **Monotonic**: `a <= b` implies `a.to_dec(m) <= b.to_dec(m)`.
- **Intermediates**: `|raw * 10^D| <= 2^31 * 10^9 < 2^61`, all in `i64`.

## Working pair: Fx32\<24\> to Dec32\<2\>

Never saturates (`100 < 2^24`).

## Checked by

- Harnesses `fx24_to_dec2_bound` (error bound per mode),
  `fx24_to_dec2_monotonic`, `fx0_to_dec9_saturates` (the pair that saturates),
  `dec2_fx24_roundtrip`.
- Unit test `to_dec_known_values` in `src/fx.rs`.
- Oracle test `to_dec` (five `D`/`F` pairs).
- Grid tests `grid_to_dec` and `grid_to_dec_monotonic`: 9 values of `F` by 7 of
  `D`, with the error bound and saturation direction asserted on every sample.
- Exhaustive tests `fx8_rounding_window`, `dec2_fx24_roundtrip`.
- `compile_fail` doctest: `to_dec::<10>` does not compile.
