# How the claims are checked

The statements of this book are of two kinds. Some are theorems about integers,
proved in the text. The others are claims that the code computes what the text
defines. Those are checked by seven independent means, and each reference page
names the specific tests and proofs behind each operation.

| Layer      | Where                 | What it establishes                                                                                                                  |
| ---------- | --------------------- | ------------------------------------------------------------------------------------------------------------------------------------ |
| Unit       | `src/*.rs`            | Values worked out by hand: every mode, every sign, every tie, every edge of the range                                                |
| Oracle     | `tests/oracle_*.rs`   | Random inputs against an exact 128-bit statement of each rounding mode                                                               |
| Grid       | `tests/grid_*.rs`     | A second, independently written 128-bit reference, over every `D`, every `F` and the extreme combinations of three-format operations |
| Exhaustive | `tests/exhaustive.rs` | Every input on small ranges: all 16-bit by 8-bit divisions, all short texts for the parser, a whole format for the round trip        |
| Proof      | `proofs/mod.rs`       | Kani model checking: for chosen formats, a property holds for every 32-bit input                                                     |
| Mutation   | `just mutants`        | Every single-token change to the source that can alter a result is detected by the tests                                             |
| Link       | `just no-panic`       | The compiled code of every public operation holds no path to a panic, on a bare-metal target                                         |

## Two references, not one

A test that compares the code with a copy of the code proves nothing. The oracle
states what a correct answer is without computing it: a candidate quotient \\( q
\\) is accepted for `Floor` when \\( q d \le n \lt (q + 1) d \\), and so on for
each mode. The grid reference computes the answer with floor division on 128-bit
integers. They were written separately and are compared with the library
separately.

## The theorems are tested too

The round trip theorem and its mirror are checked on all 310 pairs \\( (D, F)
\\), for every admissible pair of modes, on values around every power of two and
of ten and on random values. The cases outside the conditions are checked to
fail where the text says they fail.

## No panic in the compiled code

Kani proves that no input reaches a panic. That is a statement about the source.
The compiler may still keep a test and a call to the panic handler where it
cannot see what the proof knows, for example that a divisor computed three
functions earlier is not zero. Such a branch is never taken, but it is executed
code and it ties the handler into the program.

`just no-panic` checks the compiled code itself. The program in
`checks/no-panic` calls every public operation, for the working formats and for
both ends of each parameter range, with arguments the compiler cannot know. Its
panic handler calls a function that does not exist. The linker drops the handler
when nothing refers to it, and fails on the missing function when one panic path
is left. The program is built for a bare-metal target with the default release
profile and with the optimisation level for size, without link-time
optimisation, which would remove paths that an ordinary build keeps. A last
build adds a deliberate panic and must fail, which shows that the check can
still fail.

`just no-fmt` (the script `checks/no-fmt/check.sh`, part of `just build` and run
in CI) is a second check of the compiled code, for one claim: `checked_text`
writes decimal text without `core::fmt`. It builds a program that calls only
that function, for the same target and at both optimisation levels, and searches
its symbols for the formatting machinery; the same search on a program that
calls `Display` must find it.

What it does not cover: a build with overflow checks or debug assertions turned
on, where the compiler adds its own tests to every addition; other targets and
other compiler versions than the pinned one; and the formats that the program
does not instantiate.

## What the proofs cover, and what they do not

The page [Proofs and their limits](proofs.md) lists every harness with its input
domain, and states what a proof assumes. In summary:

Kani proves a property for every input of one instantiation. It is run for the
working formats (`Dec32<2>`, `Fx32<24>`, `Fx32<16>`), not for every format: the
other formats rely on the tests.

Proved for all inputs:

- `div_round` never panics and is `None` exactly in the two stated cases (all
  pairs of 64-bit integers).
- The shift kernel equals the division kernel for every 64-bit dividend, every
  shift and every mode.
- Error bounds, saturation and monotonicity of both conversions; the round trip
  for all thirty-six pairs of modes.
- Exactness of the integer operations; error bound of the decimal product; the
  widening binary product for every pair of 32-bit operands.
- Absence of panic in every operation of the 32-bit types, including the parser
  on short texts.
- The 64-bit types: the shift kernel for every dividend of a magnitude up to
  2^126; the division kernel, products, quotients and conversions on small
  operands; the value of the exact operations (sums, negation, integers,
  rescaling to more bits or digits, narrowing) for every 64-bit operand; the
  absence of panic of the binary product, of the integer factors and of
  `round_to_int` for every pair of 64-bit values. Their functions: the 128-bit
  integer root on 16-bit radicands and at the top of its range, and its absence
  of panic for every 128-bit radicand; the square root, the reciprocal, the
  hypotenuse and the mixed-format products and quotients against the definition
  of each mode on small operands; the absence of panic of the binary root and of
  the mixed-format binary product for every 64-bit value. Their exponentials and
  logarithms: the exact points; the absence of panic of both kernels and of the
  logarithms as a whole. Their sine, cosine and arctangent: the fixed cases; the
  absence of panic of the reduction for every argument, and of the kernels on
  arguments of 8 significant bits. Their interpolation: the kernel against the
  definition of each mode on 8-bit ends; the absence of panic of the binary
  `checked_lerp` for every 64-bit input, and of a table lookup for every table
  of up to four 8-bit entries. Their signals and filters: exact decoding and the
  answer of a signal description for every raw integer; the range of the
  low-pass filter for four shifts and every state; the integrator with a step of
  one for every limit and sample.
- Filters: from any state it can be in, the low-pass filter keeps its output and
  its state between its inputs, and approaches a constant input without passing
  it; the integrator keeps its sum and its value within the limits.
- Signals: decoding is exact for a 32-bit raw integer and a 16-bit factor; the
  answer of a signal description (codes, range, value) is the specified one for
  any range, codes and raw integer; a value is only sent as a raw integer that
  reads back as a value (proved for 8-bit values, factors and offsets).
- The square root is correctly rounded in every mode for every 16-bit raw value
  (`Fx32<8>` and `Dec32<2>`: the non-negative ones, and `None` for the negative
  ones). Its kernel satisfies the definition of the integer root on 16-bit
  radicands and on a 16-bit family of radicands reaching \\( 2^{61} \\). In
  `Fx32<30>` and `Dec32<9>` it cannot panic for any 32-bit raw value.

- Interpolation meets the definition of each mode for 8-bit ends and weight
  denominators up to 8; with a weight it cannot panic and stays between its ends
  for every 32-bit input; a table lookup cannot panic or read out of bounds for
  any table of up to four entries of 8-bit contents.

- The hypotenuse is correctly rounded for 8-bit legs, and cannot panic on a
  16-bit family of legs reaching the most negative value, against extreme and
  small values; the reciprocal cannot panic for any 32-bit raw value, at the
  working and at the largest scales.

- The two-limb 128-bit helper equals native 128-bit arithmetic for addition,
  subtraction, comparison and shifts, and its rounded shift meets the definition
  of every mode, for every value. The exponentials return their exact points for
  every integer argument of the working formats, and cannot panic for any 32-bit
  raw value. The logarithms return their exact points in the working formats,
  give `None` for every value up to zero at the largest scales, and cannot panic
  for any raw value in any format. The integer powers return their fixed cases
  (the power zero for every raw value, zero to every power), agree with repeated
  multiplication on the exact path for exponents up to 5, and cannot panic on
  the approximate path: its logarithm for any magnitude, its exponent for any
  multiplier, its rounding at the largest scales. The power with a fractional
  exponent returns its fixed cases for a zero base. The sine and the cosine are
  exact at zero, and their reduction and polynomials cannot panic for any input.
  Their kernel returns an ordered interval that stays within one, for the
  arguments of 8 significant bits, and the two functions cannot panic and stay
  within one for every 8-bit raw value at the scale one. The arctangent returns
  its fixed cases, and its kernel cannot panic for 4-bit coordinates.

Not proved, tested only:

- The **value** of a quotient with a run-time divisor (`checked_div`,
  `checked_div_to`, `saturating_div`, `saturating_div_to`, `checked_recip`,
  `Linear::encode` beyond 8-bit operands). A symbolic 64-bit division is beyond
  the solver. Kani proves these functions cannot panic; their results are
  established by the three test layers.
- The **value** of a square root for every 32-bit input. The proof squares the
  result, and a fully symbolic 64-bit square did not finish in the time a CI job
  allows. Inputs outside the proved families are established by the tests, which
  check the definition in 128 bits.
- The **value** of a product, a quotient or a conversion of the 64-bit types on
  full 64-bit operands: a symbolic 128-bit multiplication or division is beyond
  the solver. The tests reach every format and both ends of the range.
- The **value** of a square root, a reciprocal, a hypotenuse or a mixed-format
  product or quotient of the 64-bit types beyond the small operands above, and
  the absence of panic of the decimal ones on a full 64-bit operand: the root of
  a 128-bit radicand takes two divisions and a 128-bit product. The tests check
  the definition in 256 bits, in every format.
- The definition of each mode at 64 bits. It is proved for 8-bit operands and
  tested for 64-bit ones.
- The **value** of an exponential for a fractional argument, and of a logarithm
  outside its exact points, of a power on its approximate path, of a sine or a
  cosine away from zero, and of an arctangent. The claim is a bound against a
  real number, not an integer identity, and the kernels chain from nine to
  nineteen 64-bit products, or four 64-bit divisions for the arctangent. The
  bound is derived in the text; the tests recompute every constant, assert the
  measured error against the derived bound, and check results against a 256-bit
  reference. The same holds for the exponentials, the logarithms, the sine, the
  cosine and the arctangent of the 64-bit types, whose kernels chain forty to
  fifty 64-bit products; the rounding of a 64-bit exponential is proved free of
  panic for an integer argument only, and the trigonometric functions as a whole
  for small arguments only. And for the powers of the 64-bit types on both
  paths: the exact one ends in a 128-bit division, and the approximate one
  chains the logarithm, the exponent and that same rounding. Their fixed cases,
  the square on 8-bit values, and the absence of panic of the logarithm (at two
  scales) and of the exponent are proved.

## Other targets

The tests run on the machine that builds them: 64 bits, little-endian. The
library is meant for 32-bit processors of either byte order, so CI also runs the
whole test suite, unchanged, on three other targets.

| Target                                                         | How it runs                  | What it would catch                                                                              |
| -------------------------------------------------------------- | ---------------------------- | ------------------------------------------------------------------------------------------------ |
| `i686-unknown-linux-gnu` (32 bits)                             | natively (`just test-32`)    | a `usize` assumed to be 64 bits; a 64-bit operation done by a different library routine          |
| `s390x-unknown-linux-gnu` (big-endian)                         | under qemu (`just test-be`)  | an assumption on the order of bytes                                                              |
| `armv7-unknown-linux-gnueabi` (ARMv7, software floating point) | under qemu (`just test-arm`) | code generated wrongly, or a run-time routine that differs, on the instruction set of the target |

The ARM run uses the Linux flavour of the target, because the test harness needs
an operating system: the instruction set and the software arithmetic routines
are those of the bare-metal build, the start-up code and the memory layout are
not. It is built with optimisation, as the released library is, with overflow
checks and debug assertions kept.

The library forbids `unsafe` and never reads the bytes of a value, so none is
expected to fail; the runs turn that expectation into a check. An interpreter
such as Miri was not retained for this: it executes the tests about a hundred
times slower, which leaves a fraction of the suite, and its own purpose,
undefined behaviour in `unsafe` code, has no object here.

## Coverage

`just coverage` runs the whole test suite under `cargo llvm-cov` and reports the
lines of library code that no test executes. On the code of this release every
function is entered, and about eighty lines of library code are not run.
`checks/coverage/uncovered.txt` lists them, by file and text, and
`just coverage-check` fails in CI when the list changes: a new line that no test
runs is either covered or recorded with its reason.

Every line recorded today is of one kind: the fallback of a guard that replaced
a possible panic.

| Text of the line                                                                                                                                           | What it is                                                                                                                                                                                |
| ---------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `return 0;`, `return ZERO;`, `return (false, ZERO, 128);`, `return (ZERO, ZERO);`, `return (0, false, ZERO);`, `return None;`, `return int;`, `return y0;` | the `else` of a table lookup through `at`, or of a checked division, or of a reciprocal, whose index or divisor is valid by construction                                                  |
| `None => 0,`, `None => None,`, `None => Self(0),`, `None => return y0,`, `_ => 0,`, `_ => (0, 0),`                                                         | the same for a `match`, on one lookup or on two: a scale outside the table, a logarithm of zero, an arctangent that cannot fail, a division by the root of a high half, which is not zero |
| `}` in `src/filter.rs` and `src/filter64.rs`                                                                                                               | the end of `if let Some(slot)` in the two moving averages: the index is always inside the window                                                                                          |

These branches exist so that the compiled code holds no panic
([above](#no-panic-in-the-compiled-code)); no input reaches them, so no test
can. The comment at each one says why, and the Kani harnesses that end in
`_total` run the same functions on every input without reaching an assertion in
them.

The figure is line coverage. Branch coverage needs a nightly compiler and is not
measured; the mutation testing above is the stronger statement about branches,
since it requires that changing each condition changes a test result.

## Fuzzing

`checks/fuzz` holds one `cargo-fuzz` target per family of operations. Each reads
its operands, the rounding mode and the scales from the fuzzer's bytes, runs the
operation, and compares the result with the same exact reference model as the
oracle tests (`tests/common`). A difference, or a panic, stops the run and
leaves the input in `checks/fuzz/artifacts`.

| Target      | Operations                                                                                    | Compared with                                              |
| ----------- | --------------------------------------------------------------------------------------------- | ---------------------------------------------------------- |
| `convert`   | decimal to binary and back, rescaling within a base, rounding to an integer                   | the exact quotient rounded per mode                        |
| `arith`     | product, quotient, product and quotient by an integer, reciprocal, sums, square root, `hypot` | the exact value rounded per mode                           |
| `functions` | exponentials, logarithms, `pow`, sine, cosine, `atan2`                                        | a 256-bit reference, within the stated bound of the kernel |
| `wide`      | product, quotient, sums and conversions of `Dec64` and `Fx64`                                 | the exact quotient rounded per mode                        |
| `text`      | parsing of any text, printing and parsing back, for `Dec32` and `Dec64`                       | an independent reader of decimal text                      |

The first three choose among ten pairs of scales, from `Dec32<0>` and `Fx32<0>`
to `Dec32<9>` and `Fx32<30>`; `wide` chooses among eight, up to `Dec64<18>` and
`Fx64<62>`.

Where the property tests draw inputs from a fixed distribution, the fuzzer keeps
the inputs that reach new code and varies them, so it spends its time on the
branches that are hard to reach. `just fuzz arith 600` runs one target for ten
minutes; the `fuzz` workflow runs each for that long once a week, and `ci`
compiles them on every change (`just fuzz-check`). The inputs kept are recorded
in `checks/fuzz/corpus`, one file per target with one input per line, and every
run starts from them; `just fuzz-record arith` records them again after a run.

A run that fails is not fixed in place. Its input becomes a hand-written case in
the oracle tests (`tests/oracle_*.rs`) or in the unit tests of the module, the
case is seen to fail, and only then is the code corrected, so the failure stays
tested without the fuzzer.

Not covered by a target: the filters and signals, interpolation, the integer
power `powi`, the cross-scale `mul_to` and `div_to`, the functions of the 64-bit
types, and the `float` feature. The oracle and grid tests cover them.

## What is outside the claims

- The range check on `D` and `F` happens when code is generated. `cargo build`
  and `cargo test` report a bad parameter; `cargo check` alone does not.
- The library has no opinion on units, on what a raw value means, or on which
  mode a regulation requires. Those are the caller's.
- Timing is not constant: `div_round` returns early on an exact quotient.

## Running the checks

```bash
just build
```

```bash
just test-32
```

```bash
just test-be
```

```bash
just kani
```

```bash
just fuzz-all 60
```

```bash
just compare-check
```

```bash
just mutants
```

The run has two passes. The first tests every mutant with the unit tests and the
oracle tests, which take seconds. The second tests the mutants that the first
one missed with the whole suite, exhaustive and grid tests and documentation
examples included, which takes minutes. A mutant is caught when either pass
catches it, so the result is that of the whole suite on every mutant.

On a pull request, CI tests only the mutants of the lines the change touches
(`just mutants-diff`); every mutant is tested again on `main` after a merge that
changes code or documentation, because the documentation examples also catch
mutants. A documentation change skips Kani and the `no_std` build. A change to
repository files that no build reads runs no test (`just ci-scope`).
