# div_round, sat_i32, Rounding

## Rounding

| Mode              | Result for exact quotient `x`                     | -2.5 | -0.5 | 0.5 | 1.5 | 2.5 |
| ----------------- | ------------------------------------------------- | ---- | ---- | --- | --- | --- |
| `Floor`           | largest integer `<= x`                            | -3   | -1   | 0   | 1   | 2   |
| `Trunc`           | `x` with its fraction dropped (towards zero)      | -2   | 0    | 0   | 1   | 2   |
| `NearestTiesAway` | nearest integer; a tie goes away from zero        | -3   | -1   | 1   | 2   | 3   |
| `NearestTiesEven` | nearest integer; a tie goes to the even neighbour | -2   | 0    | 0   | 2   | 2   |

## `div_round(num: i64, den: i64, mode) -> Option<i64>`

- **Domain**: any `i64` pair.
- **Result**: `Some(round(num / den, mode))`, exact, or `None`.
- **`None` exactly when**: `den == 0`, or `den < 0` and either operand is
  `i64::MIN` (the sign normalisation would overflow).
- **Error**: `Floor`: `0 <= x - q < 1`. `Trunc`: `|x - q| < 1`, `|q| <= |x|`.
  Nearest modes: `|x - q| <= 1/2`.
- **Method**: normalise to `den > 0`, then one division gives the truncated
  quotient and its remainder; these are adjusted to the floor quotient and a
  remainder `r` in `(0, den)`, and `r` is compared with `den - r`. No `2 * r`
  and no `num + den / 2`, so there is no intermediate overflow and negative
  numerators are handled by construction.
- **Checked by**: harnesses `div_round_total` (never panics, `None` only as
  stated) and `div_round_pos_spec_8` (definition of each mode, all 8-bit
  operands); unit tests in `src/convert.rs`; tests `div_round_small_range`
  (every pair in a small window, all modes, all signs, all ties),
  `div_round_extremes`, `div_round_matches_spec`, `div_round_small_divisors`.

## Internal kernels

Not public; every rounding operation of the crate goes through one of them.

- `div_round_pos(n, d, mode)`: `div_round` for a divisor known to be positive.
  Used with the compile-time constant `10^D`, which the compiler turns into a
  multiplication.
- `shr_round(n, k, mode)`: `round(n / 2^k, mode)` with a shift and a mask, for
  `k <= 62`. Proved equal to `div_round(n, 2^k, mode)` for every `i64` dividend
  by harness `shr_round_is_div_round`, and tested for every shift by
  `shr_round_matches_div_round`.

## `sat_i32(x: i64) -> i32`

- **Result**: `x` if it fits in `i32`, else the nearer of `i32::MIN` and
  `i32::MAX`.
- **Checked by**: harness `sat_i32_correct`; test `sat_i32_clamps`.
