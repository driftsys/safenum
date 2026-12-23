# What an operation costs

The library targets 32-bit processors without a floating-point unit. This page
gives what each operation costs there, measured on the code the compiler
produces, not estimated from the source.

## How it is measured

`just insn-count` builds the program in `checks/insn-count` for
`thumbv7em-none-eabi` with the default release profile, as one codegen unit, and
runs it under `qemu-arm`, which logs every instruction it executes. One unit
keeps a count independent of the other operations the program measures: with
several, the compiler inlines within a unit only and fills the units by the size
of the whole program. Each operation runs on the same 64 pairs of raw values:
the ends of the range, a few small values, then a fixed pseudo-random sequence
over every magnitude. The rounding mode is `NearestTiesEven`, given as a
constant, as in ordinary use.

The table gives the fewest, the mean and the most instructions of one call, less
the cost of the measuring loop. The fewest is usually an early return: a zero
divisor, a result out of range, an exact case.

```text
{{#include ../../checks/insn-count/counts.txt}}
```

The formats are `Fx32<16>`, `Dec32<4>`, `Fx64<32>` and `Dec64<4>`. The rows
`_sin_fine`, `_sin_cos_fine`, `_ln_fine` and `_atan2_fine` take `Fx32<24>` and
`Dec32<6>`: the sine, the cosine, the logarithms and the arctangent have a
shorter kernel up to `Fx32<16>` and `Dec32<4>`, and these rows measure the other
one. The inputs of the exponentials and of the powers are kept inside their
domain, and those of the square roots and of the logarithms, and the bases of
the powers with a fractional exponent, are positive. The rows `_div_to_down` and
`dec64_mul_to_two` take the other path of an operation: a quotient with fewer
bits or digits than its operands (`Fx64<32>` by `Fx64<8>` into `Fx64<8>`,
`Dec64<4>` by `Dec64<1>` into `Dec64<1>`), and a decimal product whose step is
\\( 10^{24} \\) (two `Dec64<18>` into a `Dec64<12>`). The other mixed rows are
`Fx64<32>` by `Fx64<40>` into `Fx64<20>` and `Dec64<4>` by `Dec64<6>` into
`Dec64<2>`. `hypot64` is one row: the two types run the same code.

A power has more than one row, because its cost depends on the exponent more
than on the base:

- `_pow` takes the exponent from the pseudo-random sequence. Such an exponent is
  a fraction with a large denominator, which goes straight to the general
  method.
- `_pow_half`, `_pow_3_4`, `_pow_fifth` and `_pow_tenth` fix the exponent at
  1/2, 3/4, 1/5 and 1/10, on the same bases. A fraction with a small denominator
  `b` may have a rational result, so the operation first looks for the exact
  `b`-th root of the base, and these rows measure that attempt with what follows
  it. The binary types have no value 1/5, and no row for it; for 1/10 their row
  takes the nearest value, which is a fraction over \\( 2^{15} \\) or \\( 2^{31}
  \\) and costs about what `_pow` does.
- `_powi` takes an integer exponent in `0..=7`, and `_powi_large` one in
  `-64..=63`.

The most of a row is the most over its 64 inputs, not a bound on the operation.
The same program on 2,048 inputs gives a most within 5% of the table for the
exponentials, the logarithms, the sines, the arctangents and the powers, with
these exceptions: `dec64_exp10` (7% more), `dec64_pow_3_4` (10% more) and the
integer powers (up to 28% more). A quotient that goes through the software
division moves more with its operands: `fx32_div` and `dec32_div` reach 15%
more.

`just insn-count-check` compares a new run with this table, and CI runs it: a
change that moves a count shows in the review, and the table is recorded again
in the same change.

## What the figures are, and are not

An instruction count is not a time. A multiplication counts for one and takes
one or two cycles; a hardware division counts for one and takes up to twelve on
a Cortex-M4; a load from a table may miss a cache. The count is exact,
repeatable and independent of the machine that runs the emulator, which makes it
fit to compare two versions of the code. Cycle counts on a processor are a
separate measurement: see [Cycles on one processor](#cycles-on-one-processor).

The same method compares three functions with their counterparts in CMSIS-DSP:
see [Against a reference: accuracy and speed](reference-libraries.md).

The count depends on the compiler and on the target. It is recorded for the
pinned toolchain and for `thumbv7em-none-eabi`; a core without a division
instruction pays more for every division.

## Cycles on one processor

`just cycles` runs the same operations, on the same inputs and built for the
same target, on an ARM Android device, and reads its hardware counters. The
recorded device is a Pixel 5: `checks/cycles/pixel-5-core0.txt` is one of its
small cores (CPU part `0x805`) and `checks/cycles/pixel-5-core7.txt` one of its
large ones (`0x804`). The recipe fails when a mean instruction count is more
than 16 away from the table above.

Each operation runs in two ways: many times on one input before the next
("repeated"), and through the 64 inputs in order, many times ("sweep"). On the
small core, the median of the sweep is 0.60 to 1.06 cycles per instruction for
the operations of more than 20 instructions. The instruction count is thus a
fair guide to the order of the costs there, not to their exact ratio. The large
core takes 0.24 to 0.72 cycles per instruction, so the guide is weaker. Some of
its shortest operations, `fx32_mul` for one, take from 4 to about 30 cycles from
one input to another when repeated; the cause is not established.

These figures are for those cores only. The caches are warm and the same inputs
come back many times, so the largest value of a row is not a bound on the time.
They do not give the cycles of a Cortex-M or of a Cortex-R, which have not been
measured.

## Reading the table

| Kind of cost                                           | Operations                                                                                                                           | Instructions            |
| ------------------------------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------ | ----------------------- |
| Additions and comparisons                              | sums, differences, signal decoding, the update of a filter                                                                           | about 10                |
| One multiplication, a shift                            | binary product, rescaling, binary to decimal, interpolation, the 64-bit binary product                                               | 10 to 60                |
| A hardware 32-bit division                             | division by an integer, the reading of a moving average                                                                              | 20 to 40                |
| Two 64-bit multiplications                             | decimal product, decimal to binary                                                                                                   | 60 to 70                |
| A product by a 94-bit constant                         | degrees and radians                                                                                                                  | 20 to 35                |
| A software 64-bit division                             | quotient of two values, binary reciprocal, signal encoding                                                                           | 100 to 250              |
| A loop of up to 32 steps                               | square root, hypotenuse (one step per bit of the root)                                                                               | 300 to 330, 450 at most |
| Wide products                                          | exponentials; logarithms, sine and cosine, in radians or in turns, above `Fx32<16>` and `Dec32<4>`                                   | 270 to 650              |
| The same, twice, less one reduction                    | `sin_cos` and `sin_cos_turns`, above `Fx32<16>` and `Dec32<4>`                                                                       | 900 to 1,100            |
| Two wide products, then 32-bit ones                    | sine and cosine, in radians or in turns, up to `Fx32<16>` and `Dec32<4>`; twice less one reduction for `sin_cos`                     | 320 to 390, 570 to 670  |
| 32-bit products, then two wide ones                    | logarithms, up to `Fx32<16>` and `Dec32<4>`                                                                                          | 270 to 340              |
| Wide products and divisions                            | arctangent above `Fx32<16>` and `Dec32<4>`, powers (the most is the exponent 1/2)                                                    | 830 to 1,950            |
| A 32-bit division, a short reciprocal, 64-bit products | arctangent, in radians or in turns, up to `Fx32<16>` and `Dec32<4>`                                                                  | 310 to 420              |
| Four 64-bit multiplications                            | the 64-bit decimal products and conversion from decimal to binary; twice that for a product whose step exceeds \\( 10^{18} \\)       | 160 to 280              |
| A product by a 134-bit constant                        | the degrees and radians of the 64-bit types                                                                                          | 55 to 80                |
| A reciprocal, then the same                            | the quotients and the reciprocals of the 64-bit types                                                                                | 260 to 400              |
| Sums and shifts on 128 bits                            | the 64-bit signal decoding, low-pass filter and integrator                                                                           | 30 to 45                |
| A reciprocal, then a division of 128 bits              | the 64-bit signal encoding; the reading of the 64-bit moving average                                                                 | 90 to 320               |
| A 128-bit product, divided                             | the 64-bit interpolation: shifted (binary weight), by a constant (decimal weight), by a run-time reciprocal (table)                  | 50, 100, 420            |
| Sixteen steps and two divisions                        | the 64-bit square root and hypotenuse (a radicand of one word: one step per bit of its root)                                         | 550 to 650, 760 at most |
| Two-limb products                                      | the exponentials, logarithms, sine and cosine of the 64-bit types (the most is a decimal angle in turns, which divides by the scale) | 650 to 1,300            |
| The same, twice, less one reduction                    | `sin_cos` and `sin_cos_turns` of the 64-bit types                                                                                    | 1,950 to 2,250          |
| The same, or a 128-bit division                        | the powers of the 64-bit types (the most is the exponent 1/2)                                                                        | 700 to 2,300            |
| Two-limb products and divisions                        | the arctangent of the 64-bit types (four divisions)                                                                                  | 1,350, 2,000 at most    |

Three points follow for the choice of a format and of an operation.

- **Decimal arithmetic multiplies where binary arithmetic shifts.** A decimal
  product scales by \\( 10^D \\), a compile-time constant. The library divides
  by it with a multiplier prepared at compile time
  ([Rounded division](../math/division.md)), since on a 32-bit target the
  compiler would call its software division. The decimal product then costs
  about six times the binary one, with a worst case close to its mean. The same
  holds for the conversion from decimal to binary. Keep a computation in binary
  and cross once at each end.
- **The 64-bit types cost three to six times the 32-bit ones** where they
  multiply or divide, and no more: their 128-bit divisions are done with a
  reciprocal, not one bit at a time. Their sums cost the same. The square root
  costs about twice the 32-bit one: it takes the root of the high word, then one
  division and one correction. A power with a fractional exponent costs from one
  quarter more to twice as much on 64 bits as on 32.
- **A power with a simple exponent costs a little more.** A square root written
  as `checked_pow` with the exponent 1/2 costs up to half more than a power with
  an arbitrary exponent, and several times `checked_sqrt`: it first looks for
  the exact root of the numerator and of the denominator of the base, with
  square roots and no search by bits, and then takes the general method when
  there is none. Use `checked_sqrt` for a square root.
- **A mathematical function costs the same at every format, but for the sine,
  the cosine and the logarithms.** A kernel works at one precision, whatever `F`
  or `D` is. These functions have two: up to `Fx32<16>` and `Dec32<4>` a result
  needs fewer bits, and a shorter kernel takes a third to two fifths less, with
  a bound of `2^-19` of a step in place of `2^-25` or `2^-26`
  ([Sine and cosine](../math/trig.md#the-short-kernel),
  [The logarithms](../math/log.md#the-short-kernel)).
