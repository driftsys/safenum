# Fx32\<F\> to Dec32\<D\>

`fn saturating_to_dec<const D: u32>(self, mode: Rounding) -> Dec32<D>`

`fn checked_to_dec<const D: u32>(self, mode: Rounding) -> Option<Dec32<D>>`

- **Domain**: any `raw: i32`; `F <= 30` and `D <= 9`, both enforced at build
  time.
- **Result**: with `y = round(raw * 10^D / 2^F, mode)`, `saturating_to_dec`
  returns `sat(y)` and `checked_to_dec` returns `fit(y)`.
- **Saturation**: `y` can leave the range only when `10^D > 2^F`;
  `saturating_to_dec` then gives `Dec32::MIN` or `Dec32::MAX` on the side of the
  input's sign, and `checked_to_dec` gives `None`.
- **Error when in range**, in units of the value: directed modes less than
  `10^-D`; nearest modes at most `0.5 * 10^-D`.
- **Monotonic**: `a <= b` implies
  `a.saturating_to_dec(m) <= b.saturating_to_dec(m)`.
- **Intermediates**: `|raw * 10^D| <= 2^31 * 10^9 < 2^61`, all in `i64`.

## Working pair: Fx32\<24\> to Dec32\<2\>

Never saturates (`100 < 2^24`): `checked_to_dec` is always `Some`.

## Checked by

- Harnesses `fx24_to_dec2_bound` (error bound per mode),
  `fx24_to_dec2_monotonic`, `fx0_to_dec9_saturates` (the pair that saturates),
  `fx24_checked_to_dec2`, `fx0_checked_to_dec9`, `dec2_fx24_roundtrip`.
- Unit tests `to_dec_known_values`, `checked_to_dec_range`, `ceil_and_ties_up`
  in `src/fx.rs`.
- Oracle tests `to_dec` and `checked_to_dec` (five `D`/`F` pairs).
- Grid tests `grid_to_dec` and `grid_to_dec_monotonic`: 9 values of `F` by 7 of
  `D`, with the error bound and saturation direction asserted on every sample,
  both forms.
- Exhaustive tests `fx8_rounding_window`, `dec2_fx24_roundtrip`.
- `compile_fail` doctests: `saturating_to_dec::<10>` and `checked_to_dec::<10>`
  do not compile.
