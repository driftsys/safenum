# When to choose SafeNum

This page compares the crate with what a Rust programmer already knows: the
floats of the standard library, the `fixed` crate, `rust_decimal` and the
`cordic` crate. It compares properties, not speed: no timing of another crate
has been made, so this page makes no claim about it.

Each statement about another crate was checked against the documentation in its
published source, at the version given here. A later version may differ.

| Crate          | Version read |
| -------------- | ------------ |
| `fixed`        | 1.31.0       |
| `cordic`       | 0.1.5        |
| `rust_decimal` | 1.43.0       |

## The properties side by side

| Property               | SafeNum                                                             | `f32`, `f64`                                    | `fixed`                                                                                                                             | `rust_decimal`                                                     |
| ---------------------- | ------------------------------------------------------------------- | ----------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------ |
| Base                   | decimal (`Dec32`, `Dec64`) and binary (`Fx32`, `Fx64`)              | binary                                          | binary only                                                                                                                         | decimal only                                                       |
| Where the scale lives  | in the type, as a const generic                                     | in the value (the exponent)                     | in the type, as a `typenum` type                                                                                                    | in the value: 0 to 28, chosen at run time                          |
| Widths                 | 32 and 64 bits                                                      | 32 and 64 bits                                  | 8, 16, 32, 64 and 128 bits                                                                                                          | one: a 96-bit integer, a scale and a sign                          |
| Unsigned types         | no                                                                  | no                                              | yes                                                                                                                                 | no                                                                 |
| Operators `+ - * /`    | none                                                                | yes                                             | yes                                                                                                                                 | yes                                                                |
| Overflow               | `checked_` returns `None`, `saturating_` clamps; nothing else       | becomes an infinity                             | operators panic with debug assertions and may wrap without; `checked_`, `saturating_`, `wrapping_`, `overflowing_`, `strict_` forms | operators panic; `checked_` forms return `None`                    |
| Rounding of arithmetic | a `Rounding` argument (six modes) on every operation that can round | to nearest, ties to even, fixed by the hardware | no rounding argument on the arithmetic                                                                                              | no argument on the arithmetic; `round_dp_with_strategy` afterwards |
| Change of base         | explicit, with a mode and a proved bound                            | implicit when a decimal literal is read         | parsing and display round to nearest, ties to even                                                                                  | none needed: the value is decimal                                  |
| Panic in the API       | none, and none in the compiled code (`just no-panic`)               | none                                            | yes: documented per method                                                                                                          | yes: documented per method                                         |
| `no_std`               | always                                                              | the types, yes; most functions need `std`       | yes                                                                                                                                 | yes, without the `std` feature                                     |
| `const fn`             | every operation but text and two filter updates                     | arithmetic, yes; the functions, mostly not      | the arithmetic and the functions it has                                                                                             | constructors; not the arithmetic                                   |
| Dependencies           | none                                                                | none                                            | `typenum`, `az`, `bytemuck`, `half`                                                                                                 | one required, more with each feature                               |
| Oldest compiler        | 1.88                                                                | any                                             | 1.93                                                                                                                                | 1.67.1                                                             |

## Mathematical functions

| Function                    | SafeNum (`Dec32`, `Fx32`)                                                                   | `fixed`                                               | `cordic` (on `fixed` types) | `rust_decimal` (feature `maths`)                          |
| --------------------------- | ------------------------------------------------------------------------------------------- | ----------------------------------------------------- | --------------------------- | --------------------------------------------------------- |
| Square root                 | correctly rounded in the given mode                                                         | `sqrt`, `checked_sqrt`                                | `sqrt`                      | `sqrt`, "a standard Babylonian method"                    |
| Reciprocal, hypotenuse      | correctly rounded                                                                           | `recip`, `hypot`                                      | no                          | no                                                        |
| Interpolation               | `lerp` and table interpolation, rounded once                                                | `lerp`                                                | no                          | no                                                        |
| Exponential                 | \\( e^x \\), \\( 2^x \\), within one step                                                   | none: "no `log` or `exp`"                             | `exp`                       | `exp`: stops "within tolerance of roughly `0.0000002`"    |
| Logarithm                   | natural, base 2, base 10, within one step                                                   | integer logarithms only                               | no                          | `ln`, `log10`                                             |
| Power                       | integer and fractional exponents                                                            | none: "no `pow`"                                      | no                          | `powi`, `powu`, `powf`, `powd`                            |
| Sine, cosine                | within one step                                                                             | none: "no `sin` or `cos`"                             | `sin`, `cos`, `sin_cos`     | `sin`, `cos`                                              |
| Tangent, arcsine, arccosine | no                                                                                          | no                                                    | `tan`, `asin`, `acos`       | `tan`                                                     |
| Arctangent                  | `atan`, `atan2`, within one step                                                            | no                                                    | `atan`, `atan2`             | no                                                        |
| Error function, normal law  | no                                                                                          | no                                                    | no                          | `erf`, `norm_cdf`, `norm_pdf`                             |
| Constants                   | not public yet                                                                              | a `consts` module (π, e, ln 2 and others)             | no                          | π, e and others as associated constants                   |
| Stated accuracy             | one bound per function, proved or tested, in [the precision contract](../math/functions.md) | not stated for the functions it has, in what was read | none stated                 | the tolerance above for `exp`; none stated for the others |

"Within one step" is the faithful contract of
[the precision contract](../math/functions.md): the result is one of the two
representable values that enclose the exact one. The functions of SafeNum are on
the 32-bit types only; the 64-bit types have the arithmetic and the conversions.

## How the claims are checked

SafeNum states a bound for every operation and names what checks it: unit tests
with one column per rounding mode, an oracle in exact integer arithmetic, an
exhaustive run of the small formats, mutation testing with no surviving mutant,
and Kani proofs whose input domains are listed in
[Proofs and their limits](proofs.md). That page also lists what is tested but
not proved.

The documentation read for the other crates claims no proof and states no error
bound beyond what the tables above quote. This page does not judge their test
suites.

## What SafeNum leaves out, and why

- **Operators.** An operator cannot take a rounding mode or return an `Option`.
  Each rounding and each possible overflow is therefore a visible call.
- **Unsigned and narrow types.** Not refused, only not built: a signal decodes
  into the signed 32-bit or 64-bit type. They are listed as on request.
- **A run-time scale.** The scale is part of the type, so two quantities of
  different resolution cannot be added by mistake, and a value is 4 or 8 bytes.
  The cost: every scale must be known when the program is compiled.
- **More than 18 digits.** `Dec64` holds 18; `rust_decimal` holds 28.
- **Tangent, arcsine, arccosine, hyperbolic and statistical functions.** Outside
  what quantised signals and control loops need so far.
- **Database, `serde` and `defmt` integration.** Planned behind features; not
  there today.

## When another choice is better

- **Money with many digits, or values stored in a database.** Take
  `rust_decimal`: 28 digits, a scale that follows the data, operators, and
  features for `serde` and several database drivers.
- **Signal processing that wants operators, unsigned or 8-bit and 16-bit
  types.** Take `fixed`, with `cordic` for the trigonometry. Check overflow
  yourself: the plain operators may wrap in a release build.
- **A processor with a floating-point unit, and results that need not be the
  same bit for bit everywhere.** Take `f32` or `f64`. They cover twenty orders
  of magnitude at once, which no fixed-point format does.
- **A scale known only when the program runs.** SafeNum cannot express it.

## When SafeNum is the better choice

- The quantity has a defined resolution (a signal database, a regulation, a
  display) and the result must be the same on every target.
- A decimal value and a binary computation meet, and the error of each crossing
  has to be stated and bounded.
- The target has no floating-point unit, and no soft-float routine may be
  linked.
- An overflow must be a value the caller handles, never a panic and never a
  silent wrap.
- The claim "this cannot panic" or "this result is within one step" has to be
  backed by something a reviewer can run.
