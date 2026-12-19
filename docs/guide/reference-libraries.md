# Against a reference: accuracy and speed

The tests of the crate compare each function with a model written for it. This
page describes a second, independent comparison, with two libraries the crate
did not write:

- **CORE-MATH**, whose binary64 functions are correctly rounded. It is the
  reference for accuracy.
- **CMSIS-DSP**, the fixed-point library of Arm. It is the usual baseline for
  speed on a microcontroller.

Both are used by the harness in `checks/compare` only. Neither is a dependency
of the crate, which has none.

## Accuracy

`just compare-accuracy` builds the program in `checks/compare/accuracy` for the
host and runs each function on a set of inputs, in each of the six rounding
modes. For each input it takes the value of CORE-MATH and measures the distance
from the result to it, in steps of the output format. The report gives the
largest distance of each mode:

```text
{{#include ../../checks/compare/accuracy.txt}}
```

The inputs of this run are the 65,536 raw values of 16 bits and the 65,536
values whose low 16 bits are zero, which span the whole range. `refused` counts
the inputs for which the function returns `None`.

The program fails when a result is outside the
[precision contract](../math/functions.md) of its function:

- A correctly rounded function (the square root) must be within half a step in a
  nearest mode, and less than one step on the right side in a directed mode.
- A faithful function must be within \\( \tfrac{1}{2} + \eta \\) of a step in a
  nearest mode. In a directed mode it must be on the right side and less than
  \\( 1 + 2 \eta \\) steps away. The program takes \\( \eta = 2^{-16} \\), the
  largest value the contract allows.
- A refusal must be justified: the reference value does not exist or does not
  fit the format.

The square root has no CORE-MATH function, because IEEE 754 already requires a
correctly rounded square root of every implementation. Its reference is the
square root of the host.

### What the reference can resolve

The reference is a 53-bit value. A raw input of a binary format is exact in it,
and a result is below \\( 2^{31} \\) steps, so the reference is within \\(
2^{-22} \\) of a step of the true value. An input of a decimal format is rounded
once when it is divided by the scale, and the reference once more when it is
multiplied by it: within \\( 2^{-17} \\) of a step in all. Every comparison
allows \\( 2^{-17} \\) of a step for this.

So this report cannot tell a correctly rounded result from one that is wrong by
less than \\( 2^{-17} \\) of a step. The proofs of the bounds are in the pages
of [the mathematics](../math/functions.md), and the tests of the crate compare
with exact integer models. This report adds a check that does not share their
code or their author.

The figures are cut to five decimals, not rounded: a measured distance below one
step never prints as `1.00000`.

### Every 32-bit input

`just compare-accuracy --bits 32` runs every one of the \\( 2^{32} \\) raw
values, on all the processors of the host. It takes from minutes to an hour per
function, so CI does not run it. Names after the option select rows:

```bash
just compare-accuracy --bits 32 'fx32<16>_sqrt' 'dec32<4>_sqrt'
```

The square roots have been run this way, in 16 minutes on four processors:

```text
function                   inputs    refused     floor     ceil    trunc     away     even       up
fx32<16>_sqrt          2147483648 2147483648   0.99999  0.99999  0.99999  0.49999  0.49999  0.49999
fx32<30>_sqrt          2147483648 2147483648   1.00000  1.00000  1.00000  0.50000  0.50000  0.50000
dec32<4>_sqrt          2147483648 2147483648   0.99999  0.99999  0.99999  0.49999  0.49999  0.49999

function                   inputs    refused           error
arm_sqrt_q31           2147483648 2147483648         9.00000
```

No result is outside the contract. The `1.00000` and `0.50000` of `Fx32<30>` are
the resolution of the reference, not an error of a full step: a root of this
format has up to 31 bits before the point of its raw value, so a true value
within \\( 2^{-22} \\) of a step below a raw value is that raw value in the
reference. The other functions have not been run on every input.

### The rows of CMSIS-DSP

The last rows measure three functions of CMSIS-DSP against the same reference,
in their own format, Q31 (a fraction over \\( 2^{31} \\)). They have no rounding
mode, so each has one figure, and the program holds them to no bound.

`arm_sqrt_q31` refines an inverse square root three times and is up to 9 steps
away over every input (8.2 on the inputs of the short run). `arm_sin_q31` and
`arm_cos_q31` interpolate in a table of 512 entries and are up to 40,428 steps
away, which is \\( 1.9 \cdot 10^{-5} \\) of the range. Both are what the library
documents: fast approximations.

## Speed

`just compare-speed` builds the program in `checks/compare/speed` for
`thumbv7em-none-eabi` and counts instructions under `qemu-arm`, by the method of
[What an operation costs](cost.md). The C functions are compiled by `clang` for
the same processor at `-O3`, and linked into the same program. Each pair of rows
runs on the same 64 raw values.

```text
{{#include ../../checks/compare/speed.txt}}
```

CMSIS-DSP has no `Fx32<31>`, and the crate has no Q31: the rows of the crate are
in `Fx32<30>`, the nearest format. The two functions of a pair get the same 32
bits. The square roots take a positive value. The sines and cosines take an
angle in turns, which is the argument of the CMSIS functions.

These are instruction counts on a Cortex-M4 under an emulator. They are not
cycle counts, and not a measurement on a Cortex-R processor: that needs a board.
What the cost page says about [the limits of a count](cost.md) holds here.

## Reading the two together

| Function    | Instructions, crate | Instructions, CMSIS-DSP | Largest error, crate | Largest error, CMSIS-DSP |
| ----------- | ------------------- | ----------------------- | -------------------- | ------------------------ |
| square root | 392                 | 69                      | 0.5 step             | 9 steps                  |
| sine        | 668                 | 19                      | 0.5 step             | 40,428 steps             |
| cosine      | 488                 | 22                      | 0.5 step             | 40,428 steps             |

The instruction counts are means, and the errors are those of the nearest modes.
The steps of the two libraries differ by a factor of two (\\( 2^{-30} \\) and
\\( 2^{-31} \\)).

The two libraries make different choices. CMSIS-DSP is five to thirty-five times
shorter and returns an approximation, without a stated bound for these
functions. The crate returns the correctly rounded square root and a faithful
sine in the mode the caller names, the same on every target, and pays for it on
every call. Where a result within \\( 2 \cdot 10^{-5} \\) is enough and time is
short, the table is the right tool. Where a result must be reproducible, or a
directed bound is needed, it is not.

## Checked in CI

`just compare-check` runs the two reports and compares them with the recorded
files, `checks/compare/accuracy.txt` and `checks/compare/speed.txt`. CI runs it.
The `cmsis_` rows of the speed report are left out of that comparison. They
count the code a C compiler produced, and another version of `clang` gives one
or two instructions more or less: the recorded rows are those of clang 18.1.3.
The rows of the crate are compiled by the pinned Rust toolchain and are
compared. A change that moves a figure shows in the review, and the files are
recorded again in the same change:

```bash
just compare-accuracy > checks/compare/accuracy.txt
```

```bash
just compare-speed > checks/compare/speed.txt
```

`just compare-fetch` fetches CMSIS-DSP 1.16.2 and the CMSIS 6.1.0 headers it
includes into `checks/compare/target`, each by its commit id. CORE-MATH comes
with the `core-math` crate, at a pinned version.

## Adding a function

1. In `checks/compare/accuracy/src/main.rs`, add a `Row` to `fx_rows!` and to
   `dec_rows!`: the name, the class of the contract, the function on raw values
   and the CORE-MATH function. A reference in other units (turns, degrees) is
   written with an exact scaling, as the rows in turns are.
2. If CMSIS-DSP has the function, add its source file to the two `build.rs`
   files, its row to the `cmsis` module, and a pair to `operations!` in
   `checks/compare/speed/src/main.rs`.
3. Record the two reports again.
4. Run the function once on every 32-bit input, and state the result on this
   page.

A function of two arguments has no exhaustive run. Its row would take a fixed
set of pairs.
