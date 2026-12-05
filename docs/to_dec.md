# Fx\<F\>::to_dec::\<D\>

`fn to_dec<const D: u32>(self, mode: Rounding) -> Dec<D>`

- **Domain**: any `raw: i32`; `F <= 30` and `D <= 9`, both enforced at build
  time.
- **Result**: `raw' = sat(round(raw * 10^D / 2^F, mode))`.
- **Saturation**: possible only when `10^D > 2^F`; the result is then `Dec::MIN`
  or `Dec::MAX` on the side of the input's sign.
- **Error when not saturated**, in units of the value: `Floor` and `Trunc` less
  than `10^-D`; nearest modes at most `0.5 * 10^-D`.
- **Intermediates**: `|raw * 10^D| <= 2^31 * 10^9 < 2^61`, all in `i64`.

## Working pair: Fx\<24\> to Dec\<2\>

Never saturates (`100 < 2^24`).

## Checked by

- Harnesses `fx24_to_dec2_bound`, `dec2_fx24_roundtrip`.
- Tests `to_dec` (five `D`/`F` pairs), `dec2_fx24_roundtrip_identity`.
