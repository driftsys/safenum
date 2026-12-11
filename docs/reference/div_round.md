# Rounding and div_round

## Rounding

| Mode              | Result for exact quotient `x`                     | -2.5 | -0.5 | 0.5 | 1.5 | 2.5 |
| ----------------- | ------------------------------------------------- | ---- | ---- | --- | --- | --- |
| `Floor`           | largest integer `<= x`                            | -3   | -1   | 0   | 1   | 2   |
| `Ceil`            | smallest integer `>= x`                           | -2   | 0    | 1   | 2   | 3   |
| `Trunc`           | `x` with its fraction dropped (towards zero)      | -2   | 0    | 0   | 1   | 2   |
| `NearestTiesAway` | nearest integer; a tie goes away from zero        | -3   | -1   | 1   | 2   | 3   |
| `NearestTiesEven` | nearest integer; a tie goes to the even neighbour | -2   | 0    | 0   | 2   | 2   |
| `NearestTiesUp`   | nearest integer; a tie goes up: `floor(x + 1/2)`  | -2   | 0    | 1   | 2   | 3   |

`Floor`, `Ceil` and `Trunc` are the directed modes; the other three are the
nearest modes and differ only on an exact tie.

## `div_round(num: i64, den: i64, mode) -> Option<i64>`

- **Domain**: any `i64` pair.
- **Result**: `Some(round(num / den, mode))`, exact, or `None`.
- **`None` exactly when** no `i64` answer exists: `den == 0`, or
  `num == i64::MIN` with `den == -1` (the quotient is `2^63`).
- **Error**, with `x = num / den` and `q` the result: `Floor`: `0 <= x - q < 1`.
  `Ceil`: `0 <= q - x < 1`. `Trunc`: `|x - q| < 1`, `|q| <= |x|`. Nearest modes:
  `|x - q| <= 1/2`.
- **Method, positive divisor**: one division gives the truncated quotient and
  its remainder. An exact quotient is returned at once. Otherwise these are
  adjusted to the floor quotient and a remainder `r` in `(0, den)`, and `r` is
  compared with `den - r`. No `2 * r` and no `num + den / 2`, so there is no
  intermediate overflow and negative numerators are handled by construction.
- **Method, negative divisor**: the same comparison on the unsigned magnitudes
  `|num|` and `|den|`, which exist for every `i64` including `i64::MIN`; the
  sign of the quotient decides which way each mode moves the magnitude.
- **Checked by**: harnesses `div_round_total` (never panics, `None` exactly as
  stated, every `i64` pair) and `div_round_spec_8` (definition of each mode,
  every 8-bit dividend and non-zero 8-bit divisor, both signs); unit tests in
  `src/convert.rs` (`div_round_table`, `div_round_extremes`,
  `div_round_undefined`, `div_round_sign_symmetry`); tests
  `div_round_small_widths` (every 16-bit dividend against every 8-bit divisor,
  all modes), `div_round_extremes`, `div_round_matches_spec`,
  `div_round_small_divisors`, `div_round_edges`, `grid_div_round`.
- **Limit**: the kernel exists for `i64` only, so the full enumeration runs on
  small values of the 64-bit code, not on a narrow copy of it. The edges of
  `i64` are covered by `div_round_total` and the tests of extremes.

## Internal kernels

Not public. Every rounding operation of the crate goes through `div_round`
(run-time divisor of either sign) or directly through one of the two specialised
kernels.

- `div_round_pos(n, d, mode)`: `div_round` for a divisor known to be positive.
  Called by `div_round` for a positive run-time divisor, and directly with the
  compile-time constant `10^k` where the dividend fits 32 bits (`Dec32`
  `round_to_int` and `checked_rescale`), which the compiler turns into a 32-bit
  multiplication.
- `div_round_by(n, by, mode)` and `div_round_wide_by(n, by, mode)`: the same
  result as `div_round_pos` and as `div_round_wide` (`src/int128.rs`) for a
  divisor prepared at compile time as a `Divisor`, by multiplications in place
  of the division. Used for `10^k` with a 64-bit dividend (`Dec32` product and
  conversion to binary, `Dec64` `round_to_int` and `checked_rescale`) and with a
  128-bit one (`Dec64` product and conversion to binary). Derivation in
  [Rounded division](../math/division.md). Harnesses `divisor_div_rem_one`,
  `divisor_div_rem_e18`, `divisor_div_rem_e9_small`, `div_round_by_e18`,
  `divisor_div_rem_wide_e18`, `divisor_div_rem_wide_e4_small`,
  `div_round_wide_by_e18`; unit tests `divisor_constants`,
  `divisor_div_rem_matches_division`, `div_round_by_matches_div_round_pos`,
  `div_round_by_values` (one column per mode),
  `divisor_div_rem_wide_matches_division`,
  `div_round_wide_by_matches_div_round_wide`, `div_round_wide_by_values` (one
  column per mode). Limit: for a divisor other than 1 and `10^18` the value on
  full-width dividends is established by the tests, not proved.
- `div_round_wide_run(n, d, mode)`: the same result as `div_round_wide` for a
  divisor `0 < d <= 2^63` known only at run time, with a reciprocal computed
  without a division (`Reciprocal::of`). Used by the quotients of `Fx64` and
  `Dec64`. Harnesses `reciprocal_of_small` and `div_round_wide_run_small`; unit
  tests `reciprocal_of_is_exact`, `reciprocal_values`,
  `div_round_wide_run_matches_div_round_wide`, `div_round_wide_run_values` (one
  column per mode). Limit: the value on operands wider than 8 bits is
  established by the tests, not proved.
- `div_round_neg(n, d, mode)`: the negative-divisor branch of `div_round`, on
  unsigned magnitudes.
- `sqrt_round(n, mode)`: the square root of an unsigned integer rounded per
  `mode`, from `isqrt_rem(n)`, the integer root with remainder (one iteration
  per bit of the root, from the highest power of four in `n`: 32 at most).
  Derivation and tests in [The square root](../math/sqrt.md); harnesses
  `isqrt_rem_definition`, `isqrt_rem_high_radicands` and `isqrt_rem_two_words`,
  unit tests `sqrt_start_is_the_highest_power_of_four`, `isqrt_rem_table`,
  `isqrt_rem_small`, `isqrt_rem_large`, `sqrt_round_table`.
- `interp_round(y0, y1, num, den, mode)`: `y0 + (y1 - y0) * num / den` rounded
  once, for `0 < den` and `num <= den`, with the product held as an unsigned
  64-bit magnitude. Derivation in
  [Linear interpolation](../math/interpolation.md); harness
  `interp_round_spec_8`, unit test `interp_round_table`.
- `shr_round(n, k, mode)`: `round(n / 2^k, mode)` with a shift and a mask, for
  `k <= 62`. Proved equal to `div_round(n, 2^k, mode)` for every `i64` dividend
  by harness `shr_round_is_div_round`, and tested for every shift by
  `shr_round_matches_div_round`.
- `sat_i32(x)` and `fits_i32(x)`: the clamp behind every `saturating_` operation
  and the range test behind every `checked_` one. Harness `sat_i32_correct`;
  unit tests `sat_i32_edges`, `fits_i32_edges`.
