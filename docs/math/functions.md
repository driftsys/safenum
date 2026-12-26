# Mathematical functions: the precision contract

The operations of the previous chapters are exact up to one rounding. Functions
such as the square root, the exponential or the sine cannot all be held to that
standard at a reasonable cost. This chapter states what they are held to
instead. It is written before the functions: every function added to the library
is built and checked against it, and gets a page that derives its own error.

> **Status.** No function of this chapter is in release 0.1. The algebraic ones
> are written: the [square root](sqrt.md),
> [linear interpolation](interpolation.md), and the
> [reciprocal and hypotenuse](recip-hypot.md). Of the faithful ones, the
> [exponentials](exp.md), the [logarithms](log.md), the [powers](pow.md), the
> [sine and cosine](trig.md) and the [arctangent](atan.md) are written.

## Notation

Let \\( f \\) be the function, \\( x \\) the exact value of the input and \\(
y = f(x) \\) the true result, a real number. The output format has step \\( s
\\) (\\( 2^{-F} \\) or \\( 10^{-D} \\)). Write \\( y^- \\) and \\( y^+ \\) for
the two neighbours of \\( y \\) in the output format: the largest representable
value not above \\( y \\) and the smallest not below it. When \\( y \\) is
representable, \\( y^- = y^+ = y \\). The function returns \\( r \\).

## Two classes

**Algebraic functions are correctly rounded.** For the square root, linear
interpolation, the reciprocal and the hypotenuse, the result is the true value
rounded once with the requested mode:

\\[ r = \operatorname{round}_m(y). \\]

Integer powers are not in this list: the exact value of \\( x^n \\) outgrows 64
bits for general \\( n \\), so a power cannot be correctly rounded within the
cost rules below. The [integer power](pow.md) is therefore exact where its exact
value is small, and faithful elsewhere.

The conversions between [degrees and radians](angles.md) are correctly rounded
too. They are not algebraic: their factor is irrational, so no product falls on
a rounding boundary, and the factor is held with enough bits to tell the side.

This is the same guarantee as multiplication and division. It is affordable
because the question "on which side of a rounding boundary is \\( y \\)?" has an
exact integer answer: for the square root, compare an integer with a square.

**Transcendental functions are faithful.** For the exponential, the logarithms,
the trigonometric functions and their inverses, the kernel computes an
approximation \\( \hat{y} \\) with a proven bound

\\[ \lvert \hat{y} - y \rvert \le \eta s, \qquad \eta \le 2^{-16}, \\]

and the result is derived from \\( \hat{y} \\) by one rounding. The value of \\(
\eta \\) is stated per function. The guarantees are:

| Mode                      | Guarantee                                                                                            |
| ------------------------- | ---------------------------------------------------------------------------------------------------- |
| nearest (three tie rules) | \\( r \\) is \\( y^- \\) or \\( y^+ \\), and \\( \lvert r - y \rvert \le (\tfrac{1}{2} + \eta) s \\) |
| `Floor`                   | \\( r \le y \\) always, and \\( y - r < (1 + 2\eta) s \\)                                            |
| `Ceil`                    | \\( r \ge y \\) always, and \\( r - y < (1 + 2\eta) s \\)                                            |
| `Trunc`                   | \\( \lvert r \rvert \le \lvert y \rvert \\) always, same distance bound                              |

In words: a nearest mode returns one of the two neighbours of the true value,
and it is the nearer one unless the true value lies within \\( \eta s \\) of the
midpoint. A directed mode is a true bound, never on the wrong side. To keep that
promise it rounds \\( \hat{y} \mp \eta s \\) instead of \\( \hat{y} \\), so when
the true value lies within \\( 2 \eta s \\) of a representable value it may
return the next value outward.

**Exact points.** When the true result is representable and the function is
known to hit it (\\( e^0 = 1 \\), \\( \ln 1 = 0 \\), \\( \sin 0 = 0 \\), \\(
\log_2 2^k = k \\)), the result is that value in every mode.

## Why not correct rounding everywhere

Correct rounding of a transcendental function requires deciding on which side of
a boundary the true value lies. The true value can be arbitrarily close to a
boundary, so no fixed internal precision is enough in general: an implementation
needs either much wider arithmetic on every call, or a fast path with a rare
slow path. The first costs time on every call. The second makes the time depend
on the input. The gain would be at most half a step.

## Consistency

The contract is the same for every function of a class, every format and every
input in the domain. In particular:

- The bound is expressed in steps of the output format. A coarse format and a
  fine format get the same guarantee, each in its own step.
- Results are identical on every target, compiler and optimisation level. The
  kernels use integer arithmetic only.
- Outside the domain (\\( \sqrt{x} \\) for \\( x < 0 \\), \\( \ln x \\) for \\(
  x \le 0 \\)) and when the result does not fit, the `checked_` form returns
  `None`. There is no NaN and no infinity.

Monotonicity (\\( x_1 \le x_2 \\) implies \\( r_1 \le r_2 \\) for an increasing
\\( f \\)) holds for the correctly rounded functions. For a faithful function it
is not implied by the bounds above. It is claimed on a function's page only when
it has been established for that function.

## Cost

- **A fixed sequence of steps.** No loop runs until convergence and there is no
  retry at a higher precision. The number of iterations of every loop is a
  constant of the function.
- **64-bit intermediates.** Every operation is on integers of at most 64 bits,
  as for the rest of the 32-bit types. Where a kernel needs a wider value, it
  holds it as two 64-bit halves and builds the product from 32-bit pieces.
- **Few divisions.** The exponentials, the logarithms, the sine and the cosine
  evaluate polynomials by multiplication and shift, with small constant tables,
  and divide nothing. The arctangent has four 64-bit divisions for the ratio of
  its arguments, and the power with a fractional exponent two in its reduction.

This bounds the work, not the time: the library makes no constant-time claim,
and a hardware division or multiplication may itself take a time that depends on
its operands.

Because the bound is uniform, a kernel computes at its full internal precision
whatever the output format, and rounds once at the end. A coarse format costs
the same as a fine one.

## How the error is documented

Each function has a page with four parts. Parts 2 and 3 apply to the faithful
functions; a correctly rounded function has no approximation error to derive or
measure, and its page proves the rounding rule instead.

1. **The stated bound**, in the form of the table above, with its value of \\(
   \eta \\).
2. **The derivation.** The error of \\( \hat{y} \\) is the sum of three
   contributions, each bounded separately: the reduction of the argument to the
   kernel's interval, the truncation of the approximating polynomial, and the
   rounding of the intermediate products.
3. **The measured worst case**, obtained against a high-precision reference:
   over every input where the format allows it, over a stated sample otherwise.
4. **The tests and proofs** that enforce the stated bound, so that it cannot
   drift from the code.

## Using the bound

A function result enters the [error propagation](errors.md) rules like any
rounded operation, with \\( u = \tfrac{1}{2} + \eta \\) for a nearest mode and
\\( u = 1 + 2\eta \\) for a directed mode. The error already present in the
input is amplified by the derivative: to first order,

\\[ e_r \approx f'(x) e_x + \delta, \qquad \lvert \delta \rvert \le u s. \\]

## More precision

The bound is one step of the output format, so the way to a smaller error is a
finer format: `Fx32<30>` instead of `Fx32<16>`, with the same code and the same
contract. There is one implementation per function, not a fast one and a precise
one.
