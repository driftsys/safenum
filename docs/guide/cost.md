# What an operation costs

The library targets 32-bit processors without a floating-point unit. This page
gives what each operation costs there, measured on the code the compiler
produces, not estimated from the source.

## How it is measured

`just insn-count` builds the program in `checks/insn-count` for
`thumbv7em-none-eabi` with the default release profile and runs it under
`qemu-arm`, which logs every instruction it executes. Each operation runs on the
same 64 pairs of raw values: the ends of the range, a few small values, then a
fixed pseudo-random sequence over every magnitude. The rounding mode is
`NearestTiesEven`, given as a constant, as in ordinary use.

The table gives the fewest, the mean and the most instructions of one call, less
the cost of the measuring loop. The fewest is usually an early return: a zero
divisor, a result out of range, an exact case.

```text
{{#include ../../checks/insn-count/counts.txt}}
```

The formats are `Fx32<16>`, `Dec32<4>`, `Fx64<32>` and `Dec64<4>`. The inputs of
the exponentials and of the powers are kept inside their domain, and those of
the square roots and of the logarithms are positive.

`just insn-count-check` compares a new run with this table, and CI runs it: a
change that moves a count shows in the review, and the table is recorded again
in the same change.

## What the figures are, and are not

An instruction count is not a time. A multiplication counts for one and takes
one or two cycles; a hardware division counts for one and takes up to twelve on
a Cortex-M4; a load from a table may miss a cache. The count is exact,
repeatable and independent of the machine that runs the emulator, which makes it
fit to compare two versions of the code. Cycle counts on a processor are a
separate measurement.

The count depends on the compiler and on the target. It is recorded for the
pinned toolchain and for `thumbv7em-none-eabi`; a core without a division
instruction pays more for every division.

## Reading the table

| Kind of cost                | Operations                                                                                                          | Instructions   |
| --------------------------- | ------------------------------------------------------------------------------------------------------------------- | -------------- |
| Additions and comparisons   | sums, differences, signal decoding, the update of a filter                                                          | about 10       |
| One multiplication, a shift | binary product, rescaling, binary to decimal, interpolation, the 64-bit binary product                              | 10 to 60       |
| A hardware 32-bit division  | division by an integer, the reading of a moving average                                                             | 20 to 40       |
| Two 64-bit multiplications  | decimal product, decimal to binary                                                                                  | 60 to 70       |
| A software 64-bit division  | quotient of two values, binary reciprocal, signal encoding                                                          | 100 to 250     |
| A loop of 32 steps          | square root, hypotenuse                                                                                             | about 580      |
| Wide products               | exponentials, logarithms, sine and cosine                                                                           | 300 to 800     |
| Wide products and divisions | arctangent (four software divisions), powers                                                                        | 1,300 to 2,900 |
| Four 64-bit multiplications | the 64-bit decimal product and conversion from decimal to binary                                                    | 180 to 200     |
| A reciprocal, then the same | the quotients of the 64-bit types                                                                                   | 360 to 410     |
| A 128-bit product, divided  | the 64-bit interpolation: shifted (binary weight), by a constant (decimal weight), by a run-time reciprocal (table) | 50, 130, 470   |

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
  reciprocal, not one bit at a time. Their sums cost the same.
- **A mathematical function costs the same at every format.** Its kernel works
  at one precision, whatever `F` or `D` is.
