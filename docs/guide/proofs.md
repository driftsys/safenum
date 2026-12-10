# Proofs and their limits

The library carries one hundred and eight proof harnesses, run by the Kani model
checker in CI on every change that can affect them. This page says what such a
proof is, what it rests on, and where each one stops. The previous page places
the proofs among the other means of checking.

## What a Kani proof is

A harness is a small function that calls the library with unconstrained inputs
and asserts a property. Kani translates the compiled program (the compiler's
intermediate representation, after monomorphisation) into a logical formula and
hands it to a solver, which either shows that no input violates an assertion or
returns a counterexample.

Three things follow from that.

- **It is exhaustive over its inputs.** A harness with two free `i32` operands
  covers all \\( 2^{64} \\) pairs, which no test can.
- **It is a proof about one instantiation.** A harness on `Fx32<24>` says
  nothing formal about `Fx32<16>`. The other formats share the same generic
  code, and are covered by the grid tests, which sweep every format.
- **It checks more than the assertions.** Kani also reports any arithmetic
  overflow, out-of-range shift, out-of-bounds access, division by zero and
  reachable panic. "No panic" in the table below means all of these.

It is not a proof of the mathematics. The theorems of this book are proved in
the text; the harnesses check that the code satisfies the statements for the
formats they instantiate.

## What it rests on

A successful run establishes the property under these assumptions:

- **The tools are sound.** Kani, its translation and the underlying solver are
  trusted. The version is pinned in CI (0.68.0).
- **The proof is about the intermediate representation.** The code generator
  that turns it into machine code, and the processor that runs it, are outside
  the proof. The integer operations used (addition, multiplication, shifts,
  division) have one defined meaning in Rust, so this gap is narrow, but it
  exists.
- **Loop bounds are given by hand.** Harnesses over loops carry an `unwind`
  bound. Kani checks that the bound is sufficient: a bound that is too small
  fails the run, it does not hide a path.
- **A division by a power of ten is proved as a division.** The compiled code
  divides by \\( 10^k \\) with a multiplier
  ([Rounded division](../math/division.md)). A proof that carried this
  multiplication through an operation would not finish, so under Kani the
  kernels `div_round_by`, `div_round_wide_by` and `div_round_wide_run` (the
  128-bit quotient by a run-time value) are the plain division they stand for.
  This is the one place where the proved code is not the compiled code. That the
  two agree is proved separately on the compiled kernels (the `divisor_` and
  `div_round_` `_by_` harnesses below): for every 64-bit dividend by 1 and by
  \\( 10^{18} \\), and on bounded dividends otherwise. Beyond those domains it
  rests on the theorem and on the unit tests, which compare the two for every
  power of ten.
- **The harness says what it should.** A proof is only as strong as its
  assertions. They were reviewed against the text, and the mutation tests show
  that the test suite, which states the same properties, detects every change to
  the source.

## Why some proofs use small inputs

The solver's cost grows steeply with multiplications and divisions of two
unknown wide integers. Three patterns result:

- **Linear properties are proved at full width.** Conversions by a constant,
  shifts, additions, comparisons: every 32-bit or 64-bit input.
- **Division by an unknown divisor is proved panic-free only.** The value of the
  quotient is established by the tests.
- **Properties stated by squaring or multiplying back** (the rounding
  definition, the square root) are proved on 8-bit or 16-bit inputs, where the
  algorithm takes the same paths, and tested at full width.

## The harnesses

"All" means every value of the type named. Six modes are free in every harness
that takes a mode.

### Kernels

| Harness                         | Inputs                                                   | Property                                                                           |
| ------------------------------- | -------------------------------------------------------- | ---------------------------------------------------------------------------------- |
| `div_round_total`               | all `i64` pairs                                          | no panic; `None` exactly for a zero divisor and `MIN / -1`                         |
| `div_round_spec_8`              | all `i8` pairs, non-zero divisor                         | the result meets the definition of each mode                                       |
| `shr_round_is_div_round`        | all `i64`, shifts 0 to 62                                | the shift kernel equals `div_round` by the power of two                            |
| `div_nz_total`                  | all `u64` pairs                                          | no panic; zero for a zero divisor, at most the dividend otherwise                  |
| `div_nz_value_small`            | `u16` dividend, non-zero `u8` divisor                    | the quotient                                                                       |
| `divisor_div_rem_one`           | all `u64`, divisor 1                                     | the multiplied quotient and remainder are those of the division                    |
| `divisor_div_rem_e18`           | all `u64`, divisor \\( 10^{18} \\)                       | the same                                                                           |
| `divisor_div_rem_e9_small`      | dividends below \\( 2^{40} \\), divisor \\( 10^9 \\)     | the same                                                                           |
| `div_round_by_e18`              | all `i64`, divisor \\( 10^{18} \\)                       | `div_round_by` equals `div_round_pos`                                              |
| `divisor_div_rem_wide_e18`      | dividends below \\( 2^{70} \\), divisor \\( 10^{18} \\)  | the 128-bit quotient and remainder are those of the division                       |
| `divisor_div_rem_wide_e4_small` | dividends below \\( 2^{24} \\), divisor \\( 10^4 \\)     | the same                                                                           |
| `div_round_wide_by_e18`         | magnitudes below \\( 2^{70} \\), divisor \\( 10^{18} \\) | `div_round_wide_by` equals `div_round_wide`                                        |
| `reciprocal_of_small`           | `u8` divisor                                             | the reciprocal computed at run time is the one the division defines; none for zero |
| `div_round_wide_run_small`      | `i8` dividend, divisor below 16                          | the compiled `div_round_wide_run` equals `div_round_wide`; zero for a zero divisor |
| `sat_i32_correct`               | all `i64`                                                | clamps, identity inside the range                                                  |
| `isqrt_rem_definition`          | radicands below \\( 2^{16} \\)                           | \\( q^2 + \rho = n \\) and \\( \rho \le 2q \\)                                     |
| `isqrt_rem_high_radicands`      | \\( n = k \cdot 2^{45} \\), `k: u16`                     | the same, on radicands up to \\( 2^{61} \\)                                        |
| `interp_round_spec_8`           | `i8` ends, weight `num / den`, `den` up to 8             | the result meets the definition of each mode and lies between the ends             |

### Decimal type

| Harness                       | Format                          | Inputs                  | Property                                                                        |
| ----------------------------- | ------------------------------- | ----------------------- | ------------------------------------------------------------------------------- |
| `dec_add_sub_total`           | `Dec32<2>`                      | all `i32` pairs         | no panic; checked and saturating forms agree                                    |
| `dec2_from_int_exact`         | `Dec32<2>`                      | all `i32`               | `Some` exactly when it fits, then exact                                         |
| `dec2_mul_int_exact`          | `Dec32<2>`                      | all `i32` pairs         | `Some` exactly when the product fits                                            |
| `dec2_div_int_total`          | `Dec32<2>`                      | all `i32` pairs         | no panic; `None` exactly for 0 and `MIN / -1`; magnitude bound                  |
| `dec2_round_to_int_bounded`   | `Dec32<2>`                      | all `i32`               | no panic; magnitude at most that of the raw value                               |
| `dec_rescale_2_4`             | `Dec32<2>`, `<4>`               | all `i32`               | exact when widening; error bound of the mode when narrowing                     |
| `dec2_mul_to_bound`           | `Dec32<2>`                      | all `i32` pairs         | within one step on the side of the mode; `None` only out of range               |
| `dec_mul_to_0_0_2_exact`      | `Dec32<0>` to `<2>`             | `i32` by `i16`          | `Some` exactly when it fits, then exact                                         |
| `dec_div_to_total`            | `<0>`/`<9>`, `<9>`/`<0>`, `<2>` | all `i32` pairs         | no panic on either scaling path; `None` on a zero divisor. **Value not proved** |
| `dec2_parse_total`            | `Dec32<2>`                      | all texts up to 4 bytes | no panic, no out-of-bounds read                                                 |
| `dec2_sqrt_correctly_rounded` | `Dec32<2>`                      | all `i16` raw values    | `None` for negatives; correctly rounded root otherwise                          |

### Binary type

| Harness                       | Format                                                              | Inputs                                                                             | Property                                                                                                        |
| ----------------------------- | ------------------------------------------------------------------- | ---------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------- |
| `fx_add_sub_total`            | `Fx32<24>`                                                          | all `i32` pairs                                                                    | no panic; add, sub, neg, abs agree with each other                                                              |
| `fx24_from_int_exact`         | `Fx32<24>`                                                          | all `i32`                                                                          | `Some` exactly for -128 to 127, then exact                                                                      |
| `fx24_mul_int_exact`          | `Fx32<24>`                                                          | all `i32` pairs                                                                    | `Some` exactly when the product fits                                                                            |
| `fx24_div_int_total`          | `Fx32<24>`                                                          | all `i32` pairs                                                                    | no panic; `None` exactly for 0 and `MIN / -1`; magnitude bound                                                  |
| `fx24_mul_total`              | `Fx32<24>`                                                          | all `i32` pairs                                                                    | no panic; between the floor of the product and the next value, clamped                                          |
| `fx24_checked_mul_consistent` | `Fx32<24>`                                                          | all `i32` pairs                                                                    | checked equals saturating where `Some`; `None` only where it clamps                                             |
| `fx24_div_total`              | `Fx32<24>`                                                          | all `i32` pairs                                                                    | no panic; `None` on a zero divisor. **Value not proved**                                                        |
| `fx_div_to_total`             | `<0>`/`<30>`, `<24>`/`<16>`                                         | all `i32` pairs                                                                    | no panic on either scaling path. **Value not proved**                                                           |
| `fx_saturating_div_total`     | `<0>`/`<30>`, `<30>`/`<0>`, `<24>`                                  | all `i32` pairs                                                                    | no panic on either scaling path; `None` exactly on a zero divisor. **Value not proved**                         |
| `fx_saturating_div_clamps`    | `<0>`/`<30>`                                                        | all 8-bit pairs                                                                    | equal to the checked quotient where there is one, else the end on the side of the sign                          |
| `fx24_round_to_int_bound`     | `Fx32<24>`                                                          | all `i32`                                                                          | error bound per mode                                                                                            |
| `fx_display_bound`            | `Fx32<30>`, `<8>`, `<0>` into 9 digits                              | all `i32`                                                                          | error bound per mode; exact when the digits cover the bits                                                      |
| `fx_rescale_16_24`            | `Fx32<16>`, `<24>`                                                  | all `i32`                                                                          | exact when widening; error bound of the mode when narrowing                                                     |
| `fx_mul_to_16_24_16_total`    | `<16>` by `<24>` to `<16>`                                          | all `i32` pairs                                                                    | no panic; between the floor of the product and the next value, clamped                                          |
| `fx_checked_mul_to_16_24_16`  | `<16>` by `<24>` to `<16>`                                          | all `i32` pairs                                                                    | checked equals saturating where `Some`                                                                          |
| `fx_mul_to_0_0_24_exact`      | `<0>` by `<0>` to `<24>`                                            | all `i32` pairs                                                                    | exact when it fits, clamped by sign otherwise                                                                   |
| `fx8_sqrt_correctly_rounded`  | `Fx32<8>`                                                           | all `i16` raw values                                                               | `None` for negatives; correctly rounded root otherwise                                                          |
| `sqrt_total`                  | `Fx32<30>`, `Dec32<9>`                                              | all `i32`                                                                          | no panic; `None` exactly for negatives; result not negative                                                     |
| `recip_total`                 | `Fx32<24>`, `Dec32<2>`; also `Fx32<30>`, `Dec32<9>`                 | all `i32`                                                                          | no panic; `None` exactly for zero or out of range (first two formats); sign of the result. **Value not proved** |
| `hypot_correctly_rounded_8`   | `Fx32<16>`, `Dec32<2>`                                              | all `i8` pairs                                                                     | correctly rounded in every mode; same in both types                                                             |
| `hypot_total`                 | `Fx32<16>`, `Dec32<2>`                                              | one leg `k * 2^16` for all `i16` `k`, the other in {0, 1, -1, `MAX`, `MIN`, 65536} | no panic; `None` with `MIN`; result not below the first leg                                                     |
| `lerp_total`                  | `Fx32<16>` with `Fx32<8>` weight, `Dec32<2>` with `Dec32<2>` weight | all `i32` triples                                                                  | no panic; `None` exactly outside `[0, 1]`; result between the ends                                              |
| `interp_total`                | `Fx32<8>` to `Fx32<16>`                                             | all tables of up to 4 entries of `i8` values, any order                            | no panic, no out-of-bounds read; result between two adjacent values whose points bracket the input              |

### Wide arithmetic, exponentials, logarithms, powers and trigonometry

| Harness                       | Formats                                                             | Inputs                                                                                                                                                      | Property                                                                                                                                                                                                                                   |
| ----------------------------- | ------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `wide_matches_u128`           | two-limb helper                                                     | all pairs of 128-bit values, every shift count                                                                                                              | addition, subtraction, comparison and both shifts equal native 128-bit arithmetic                                                                                                                                                          |
| `wide_shr_round_spec`         | two-limb helper                                                     | all 128-bit values, shifts 1 to 130                                                                                                                         | the rounded shift meets the definition of every mode                                                                                                                                                                                       |
| `exp_exact_points`            | `Fx32<24>`, `Dec32<2>`                                              | every integer argument from -128 to 127                                                                                                                     | no panic; `2^n` and decimal `10^n` exact when representable, `None` above the range; `e^0` and `10^0` one.                                                                                                                                 |
| `exp_total`                   | `Fx32<24>`, `Dec32<2>`                                              | all `i32`, the three functions                                                                                                                              | no panic anywhere in the reduction, the kernel and the rounding; never negative; zero gives one; `MIN` gives zero or one step; `MAX` gives `None`. **Value not proved**                                                                    |
| `log_exact_points`            | `Fx32<16>`, `Dec32<2>`                                              | every power of two and of ten of the formats                                                                                                                | `log2` of a power of two and `log10` of a power of ten are the exact integer, `ln 1` is zero, in every mode                                                                                                                                |
| `log_of_non_positive_is_none` | `Fx32<30>`, `Dec32<9>`                                              | all `i32` up to zero, the three functions                                                                                                                   | `None`                                                                                                                                                                                                                                     |
| `log_kernel_total`            | the kernel shared by every format                                   | all positive `i32`                                                                                                                                          | no panic in the reduction, the table lookups and the polynomial; the result is below 31. **Value not proved.**                                                                                                                             |
| `log_round_total`             | the scaling and rounding shared by every format                     | every kernel result and offset below 31, every normalised constant, shifts 33 to 65                                                                         | no panic. With the harness above: no logarithm can panic, in any format                                                                                                                                                                    |
| `pow_log_total`               | the wide logarithm behind the powers                                | every magnitude from 1 to 2^31                                                                                                                              | no panic in the two reductions, the table lookups and the polynomial; the result is at most 31. **Value not proved.**                                                                                                                      |
| `pow_u64_small_exponents`     | the exact integer power                                             | every 8-bit base, alone or times 2^12, exponents 1 to 5                                                                                                     | equal to repeated multiplication: the value when it fits, `None` when a product overflows                                                                                                                                                  |
| `pow_exponent_total`          | the exponent of the approximate path                                | every 128-bit logarithm, every 64-bit multiplier, either sign                                                                                               | no panic; the integer part is within -257 to 256                                                                                                                                                                                           |
| `pow_round_total`             | the rounding of the approximate path, at the scales 2^30 and 10^9   | every integer part from -257 to 256, every 64-bit fraction                                                                                                  | no panic. With `pow_log_total` and the harness above: the approximate path cannot panic.                                                                                                                                                   |
| `powi_trivial`                | `Fx32<16>`, `Dec32<2>`                                              | all `i32` for the power 0; zero with every exponent                                                                                                         | `x^0` is one; zero to a positive power is zero, to a negative one `None`; in every mode                                                                                                                                                    |
| `powi_small_total`            | `Fx32<4>`, `Dec32<1>`                                               | every 8-bit raw value, exponents -8 to 8                                                                                                                    | no panic on the exact path (the only one these arguments reach); the result has the sign of the exact one; `x^1` is `x`; zero to a negative power is `None`. **Value not proved.**                                                         |
| `pow_root_small`              | the exact integer root                                              | every 8-bit radicand, indices 2 to 4                                                                                                                        | a root returned is a root; `None` only when no integer is one                                                                                                                                                                              |
| `wide_mul_shr_total`          | the shifted 128-bit product                                         | all pairs of 128-bit values, shifts 1 to 127                                                                                                                | no panic. With the three harnesses of the approximate path, every stage of the fractional power but the shift of its exponent (by `30 - bits`, a constant of the format) is covered. **Value not proved** (unit test against big integers) |
| `pow_of_zero`                 | `Fx32<16>`                                                          | zero with every exponent of the format                                                                                                                      | zero to a positive power is zero, to a negative one `None`, to zero one; in every mode. The other fixed cases are tested only: a symbolic base makes the solver follow the whole approximation                                             |
| `pow_of_zero_dec`             | `Dec32<2>`                                                          | zero with every 8-bit raw exponent                                                                                                                          | the same in decimal: the reduction of the exponent against a decimal scale                                                                                                                                                                 |
| `trig_poly_total`             | the polynomials of the sine and the cosine                          | every squared argument up to one quarter                                                                                                                    | no step of Horner's rule underflows; the value is at most the leading coefficient                                                                                                                                                          |
| `trig_reduce_total`           | the reduction by a quarter turn                                     | every 64-bit argument, every 128-bit constant                                                                                                               | no panic; the rest is at most one half                                                                                                                                                                                                     |
| `trig_magnitude_total`        | the kernel, sine and cosine                                         | the rests of 8 significant bits at the top of the range (up to one half) and at its bottom, at the scales `2^30` and `10^9`, without the exact leading term | no panic; the interval is ordered and its upper end is at most one. The other rests are tested only: 64 symbolic bits through fifteen to nineteen products are beyond the solver                                                           |
| `trig_zero`                   | every `Fx32<F>` and `Dec32<D>` kernel entry; `Fx32<24>`, `Dec32<2>` | the argument zero                                                                                                                                           | the sine is zero and the cosine one, in every mode. Only the fixed case is reached                                                                                                                                                         |
| `trig_small_total`            | `Fx32<0>`, `Dec32<0>`, sine and cosine                              | every 8-bit raw value (up to 127 radians: every quadrant)                                                                                                   | no panic; the result is within one, in every mode                                                                                                                                                                                          |
| `atan2_fixed_cases`           | `Fx32<24>`, `Dec32<2>`                                              | the origin; zero with every positive abscissa                                                                                                               | `None` at the origin; zero on the positive `x` axis, in every mode                                                                                                                                                                         |
| `atan_angle_small`            | the kernel of the arctangent, at the scales `2^24` and `100`        | every pair of 4-bit coordinates, every octant                                                                                                               | no panic; the interval is ordered and its upper end is below `pi`. Larger coordinates are tested only: the four divisions are beyond the solver                                                                                            |

### Conversions

| Harness                  | Formats                   | Inputs                   | Property                                                                     |
| ------------------------ | ------------------------- | ------------------------ | ---------------------------------------------------------------------------- |
| `dec2_to_fx24_bound`     | `Dec32<2>` to `Fx32<24>`  | all `i32`                | no panic; saturates outside the range; half-step bound for nearest modes     |
| `dec2_to_fx24_monotonic` | `Dec32<2>` to `Fx32<24>`  | all ordered `i32` pairs  | order kept, across saturation too                                            |
| `dec2_checked_to_fx24`   | `Dec32<2>` to `Fx32<24>`  | all `i32`                | `Some` exactly inside the range, equal to the saturating form                |
| `fx24_to_dec2_bound`     | `Fx32<24>` to `Dec32<2>`  | all `i32`                | never saturates; error bound per mode                                        |
| `fx24_to_dec2_monotonic` | `Fx32<24>` to `Dec32<2>`  | all ordered `i32` pairs  | order kept                                                                   |
| `fx24_checked_to_dec2`   | `Fx32<24>` to `Dec32<2>`  | all `i32`                | always `Some`, equal to the saturating form                                  |
| `dec2_fx24_roundtrip`    | `Dec32<2>` and `Fx32<24>` | raw from -12800 to 12799 | identity when the way back is nearest, one step otherwise; all 36 mode pairs |
| `fx0_to_dec9_saturates`  | `Fx32<0>` to `Dec32<9>`   | all `i32`                | exact for -2 to 2, clamped by sign outside                                   |
| `fx0_checked_to_dec9`    | `Fx32<0>` to `Dec32<9>`   | all `i32`                | `Some` exactly for -2 to 2                                                   |

### Signals

| Harness                 | Format           | Inputs                                                                                      | Property                                                                        |
| ----------------------- | ---------------- | ------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------- |
| `signal_decode_exact`   | `Linear<2>`      | all `i64` raw integers with any coding; `i32` raw integer by `i16` factor                   | no panic; `Some` exactly when `raw * factor + offset` fits, then exact          |
| `signal_encode_total`   | `Linear<2>`      | all `i32` values, any coding                                                                | no panic; magnitude below `2^32`. **Value not proved**                          |
| `signal_encode_8`       | `Linear<1>`      | all 8-bit values, factors and offsets                                                       | equal to the rounded division of `value - offset` by the factor, every mode     |
| `signal_round_trip_8`   | `Linear<1>`      | all 8-bit raw integers, factors and offsets                                                 | encoding a decoded value gives the raw integer back, every mode                 |
| `signal_def_total`      | `SignalDef<2>`   | any range, codes and raw integer                                                            | the answer of `decode` case by case (codes, range, exact value or `OutOfRange`) |
| `signal_def_encode_8`   | `SignalDef<1>`   | any range and codes; every 8-bit value, factor and offset                                   | a value is sent exactly when its raw integer reads back as a value              |
| `signal64_decode_exact` | `Linear64<2>`    | all `i64` raw integers with any coding; `i32` raw integer by `i16` factor, any `i64` offset | no panic; `Some` exactly when `raw * factor + offset` fits, and then that value |
| `signal64_encode_8`     | `Linear64<1>`    | all 8-bit values, factors and offsets                                                       | equal to `div_round` of `value - offset` by the factor, and `Some`              |
| `signal64_round_trip_8` | `Linear64<1>`    | all 8-bit raw integers, factors and offsets                                                 | encoding a decoded value gives the raw integer back, in every mode              |
| `signal64_def_total`    | `SignalDef64<2>` | any range, codes, coding and raw integer                                                    | the answer of `decode` case by case (codes, range, exact value or `OutOfRange`) |
| `signal64_def_encode_8` | `SignalDef64<1>` | any range and codes; every 8-bit value, factor and offset                                   | a value is sent exactly when its raw integer reads back as a value              |

### Filters

| Harness                                  | Formats                                      | Inputs                                                          | Property                                                                                                                                                                    |
| ---------------------------------------- | -------------------------------------------- | --------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `low_pass_stays_between_its_inputs`      | `LowPass<16>`, every shift                   | any two bounds, any state and sample between them               | the output before and after the sample, and the next state, stay between the bounds: the induction step of F1                                                               |
| `low_pass_approaches_a_constant_input`   | `LowPass<16>`, shifts 0, 1, 4, 30            | any input, any state between the start and the input            | the distance of the state to the input shrinks and keeps its side; an output equal to the input stays                                                                       |
| `low_pass_new_total`                     | `LowPass<16>`                                | every shift, all `i32` values                                   | `None` exactly above a shift of 30; the state is the value times `2^shift`, at the start and after `reset`                                                                  |
| `low_pass64_stays_between_its_inputs`    | `LowPass64<32>`, shifts 0, 1, 31, 62         | any two `i64` bounds, any 128-bit state and sample between them | the output before and after the sample, and the next state, stay between the bounds                                                                                         |
| `low_pass64_approaches_a_constant_input` | `LowPass64<32>`, shifts 0, 1, 4, 62          | any `i64` input, any state between the start and the input      | the distance of the state to the input shrinks and never changes side; an output equal to the input stays                                                                   |
| `low_pass64_new_total`                   | `LowPass64<32>`                              | every shift, all `i64` values                                   | `None` exactly above a shift of 62; the state is the value times `2^shift`, also after `reset`                                                                              |
| `moving_average64_window_3`              | `MovingAverage64<32, 3>`                     | five 16-bit samples, alone or moved by `2^40`                   | the length, and the mean of the window rounded as each mode defines                                                                                                         |
| `integrator64_within_limits`             | `Integrator64<32>`, the step one             | any `i64` limits and sample, any sum within the limits          | the limits of the sum are the limits given; the sum stays within them and the value read is the sum                                                                         |
| `integrator64_small`                     | `Integrator64<32>`, steps 1/1024, 0.75 and 1 | 8-bit limits and sample, any sum within the limits              | refused exactly when no step fits; the limits of the sum are the extreme sums inside the limits; the value is the product rounded as each mode defines, within the limits   |
| `moving_average_window_3`                | `MovingAverage<16, 3>`                       | five samples, all `i32`                                         | length, and the mean of the samples held as `div_round` gives it, after each sample                                                                                         |
| `integrator_within_limits`               | steps 1/1024, 0.75 and 1                     | any limits, any sum between its limits, any sample              | refused exactly when no step fits; the limits of the sum are the extreme ones; the sum stays within them; the value is the quotient of `div_round`, within the limits given |
| `integrator_total`                       | step in `Fx32<30>`                           | all `i32` step, limits and sample; sum at zero or at a limit    | no panic; `None` exactly for a step that is not positive, limits that do not hold zero, or limits that hold no whole step                                                   |

### The 64-bit types

| Harness                     | Formats                                                                                                 | Inputs                                                           | Property                                                                                                                                                                                                                                   |
| --------------------------- | ------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `wide_div_round_small`      | the 128-bit division kernel                                                                             | every 8-bit dividend, divisors 1 to 15                           | the rounding each mode defines, read on the remainder                                                                                                                                                                                      |
| `wide_shr_round_definition` | the 128-bit shift kernel                                                                                | every dividend of a magnitude up to 2^126, every shift up to 126 | the rounding each mode defines for a division by a power of two                                                                                                                                                                            |
| `wide_fit_and_sat`          | the two range functions                                                                                 | all `i128`                                                       | `Some` exactly inside the `i64` range; clamped to the end on the side of the sign                                                                                                                                                          |
| `wide_exact_ops_total`      | `Fx64<32>`, `Dec64<9>`; narrowing of `Fx64<30>`                                                         | all `i64` pairs                                                  | checked sums, differences, negation and absolute value are the 128-bit result where it fits and `None` elsewhere; the saturating ones are it clamped; narrowing is `Some` exactly in the `i32` range and widening gives the raw value back |
| `wide_scaling_total`        | `Fx64<32>`, `Dec64<9>`; rescaling `Fx64<16>` to 48 and 3 bits, `Dec64<2>` to 5 digits and 1; `Fx64<62>` | all `i64`, every mode                                            | an integer or a value with more bits or digits is the exact multiple where it fits and `None` elsewhere; fewer bits or digits always has a result; no panic in `round_to_int`                                                              |
| `wide_int_factors_total`    | `Fx64<32>`, `Dec64<9>`, `Dec64<18>`                                                                     | all `i64` pairs                                                  | no panic in `checked_mul_int`, `checked_div_int`, `round_to_int`; the product is `Some` exactly when it fits 64 bits                                                                                                                       |
| `fx64_mul_total`            | `Fx64<32>`                                                                                              | all `i64` pairs                                                  | no panic; the checked value is the saturating one, and where it is `None` the saturating one is the end on the side of the sign                                                                                                            |
| `wide_mul_div_small`        | `Fx64<3>`, `Dec64<1>`                                                                                   | all 8-bit pairs                                                  | product and quotient are the rounding each mode defines; `None` exactly for a zero divisor                                                                                                                                                 |
| `wide_conversions_small`    | `Dec64<2>` and `Fx64<5>`                                                                                | all 16-bit raw values                                            | both conversions are the rounding each mode defines; checked and saturating forms agree                                                                                                                                                    |
| `dec64_parse_total`         | `Dec64<2>`                                                                                              | every text of up to four bytes                                   | no panic; the value or the error of `Dec32<2>`                                                                                                                                                                                             |

### Floating point (feature `float`)

The conversions of [the reference page](../reference/float.md). Kani reasons on
the bits of a float exactly, so the harnesses compare with the processor's own
operations where those are correctly rounded.

| Harness                  | Inputs                         | Property                                                                           |
| ------------------------ | ------------------------------ | ---------------------------------------------------------------------------------- |
| `fx24_from_f64_total`    | all `f64` bits                 | no panic; `None` for a NaN, an infinity and beyond the range, `Some` inside it     |
| `fx24_from_f32_total`    | all `f32` bits                 | the same                                                                           |
| `fx24_from_f64_value`    | all `f64` between -128 and 127 | `Floor` and `Ceil` bracket the float scaled by \\( 2^{24} \\); each mode gives one |
| `fx24_f64_round_trip`    | all `i32`                      | `Fx32<24>` to `f64` and back returns the value, in every mode                      |
| `fx0_to_f32_is_the_cast` | all `i32`                      | nearest-even equals the processor's conversion; directed modes bracket it          |
| `dec2_from_f64_total`    | all `f64` bits                 | no panic; `None` for a NaN, an infinity and beyond the range, `Some` inside it     |
| `dec2_to_f64_small`      | all `i16`                      | finite, of the sign of the value, every mode between `Floor` and `Ceil`            |

The decimal conversion to a float divides 128 bits by the scale: its value is
proved on 16-bit inputs only, and rests on the oracle and grid tests beyond.

## Where the proofs stop

| Not proved                                                                                                                                                                                                                                                                                                                                                  | Established by                                                                                                                                                                                                                                                                           |
| ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Value of a quotient with a run-time divisor                                                                                                                                                                                                                                                                                                                 | unit, oracle, grid and exhaustive tests                                                                                                                                                                                                                                                  |
| Rounding definition of `div_round` beyond 8 bits                                                                                                                                                                                                                                                                                                            | exhaustive test on 16-bit by 8-bit, oracle tests at 64 bits                                                                                                                                                                                                                              |
| Value of a square root beyond the proved families                                                                                                                                                                                                                                                                                                           | oracle, grid and exhaustive tests, checked by squaring in 128 bits                                                                                                                                                                                                                       |
| Value of a table lookup, and of a lerp beyond 8-bit ends or weight denominators above 8                                                                                                                                                                                                                                                                     | oracle, grid and exhaustive tests against a 128-bit reference                                                                                                                                                                                                                            |
| A hypotenuse with two free 32-bit legs                                                                                                                                                                                                                                                                                                                      | oracle, grid and exhaustive tests; the unit tests at the top of the range                                                                                                                                                                                                                |
| Value of an exponential of a fractional argument (a bound against a real number, through nine wide products)                                                                                                                                                                                                                                                | constants recomputed by the reference, measured error asserted against its bound, oracle, grid and exhaustive tests                                                                                                                                                                      |
| Value of a logarithm outside its exact points (a bound against a real number, through eleven wide products)                                                                                                                                                                                                                                                 | constants recomputed by the reference, measured error asserted against its bound, oracle, grid and exhaustive tests                                                                                                                                                                      |
| Value of a power outside the fixed cases (exact rational arithmetic on 64 bits, or a bound against a real number through a 128-bit logarithm)                                                                                                                                                                                                               | constants recomputed by the reference, measured error of the logarithm asserted against its bound, known values from exact rational arithmetic, oracle, grid and exhaustive tests                                                                                                        |
| Value of a sine or a cosine away from zero, and the absence of panic of the whole function beyond 8-bit arguments at the scale one (a bound against a real number, through fifteen to nineteen wide products)                                                                                                                                               | constants recomputed by the reference, the interval checked to contain the true value and measured against its bound, known values, oracle, grid and exhaustive tests                                                                                                                    |
| Value of an arctangent away from the positive `x` axis, and the absence of panic of the whole function beyond 4-bit coordinates (a bound against a real number, through four 64-bit divisions)                                                                                                                                                              | constants recomputed by the reference, the interval checked to contain the true value and measured against its bound, known values, oracle, grid and exhaustive tests                                                                                                                    |
| Value, and absence of panic, of a 64-bit quotient, decimal product or conversion on full 64-bit operands (a symbolic 128-bit division or product)                                                                                                                                                                                                           | the 128-bit kernels are proved on small operands; unit, oracle, grid and exhaustive tests reach every format and both ends of the range                                                                                                                                                  |
| Value of a 64-bit signal encoding beyond 8-bit operands, and its absence of panic on full operands; the 64-bit low-pass filter for the shifts other than those listed; the 64-bit moving average beyond 16-bit samples and the integrator with a step other than one beyond 8-bit limits (a symbolic division of 128 bits, or a symbolic shift of 128 bits) | the reciprocal is compared with the division by the unit tests of `src/convert.rs`; unit, oracle, grid and exhaustive tests against exact integer arithmetic over the whole `i64` range, every shift and every format of the step; the same outputs as the 32-bit types on 32-bit values |
| The 64 by 64 product from 32-bit pieces (the equivalence of two multipliers did not finish, even for 8-bit operands)                                                                                                                                                                                                                                        | unit test on carry patterns and 200,000 pairs against native 128-bit arithmetic; every exponential test; `exp_total` shows it cannot overflow                                                                                                                                            |
| Any format without a harness                                                                                                                                                                                                                                                                                                                                | grid tests over every `D` and every `F`                                                                                                                                                                                                                                                  |
| The parser on texts longer than 4 bytes                                                                                                                                                                                                                                                                                                                     | exhaustive test on 299,593 short texts, oracle tests                                                                                                                                                                                                                                     |
| The round trip for formats other than the working pair                                                                                                                                                                                                                                                                                                      | grid tests on all 310 pairs, both directions                                                                                                                                                                                                                                             |

## What no layer covers

- **Timing and stack use.** Nothing here measures or bounds them on a target.
  Loop counts are fixed where the text says so, but that is a statement about
  the source, not about a processor.
- **The compiler back end and the hardware.** See the assumptions above. A
  project that needs this closed runs the test suite on its target.
- **Use.** Units, the meaning of a raw value, the choice of a format and of a
  rounding mode are the caller's. A correct operation applied to the wrong
  quantity is outside every check.

## Running them

```bash
just kani
```

A single harness: `cargo kani --harness dec2_fx24_roundtrip`.

CI runs the harnesses in four parts side by side, `just kani-shard 0 4` to
`just kani-shard 3 4`: the harnesses are taken in the order of their names and
dealt out in turn, so the four parts together are `just kani`. The time of a
proof is not stable: the same harness on the same code has taken from seven
minutes to over an hour on different runners. A part that is cut by its time
limit on a harness the change did not touch is run again.
