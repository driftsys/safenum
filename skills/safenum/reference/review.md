# Review checklist

Check code that uses SafeNum against each line. A "no" is a finding.

## Formats

- Does each `D` come from a stated resolution, and not from convenience?
- For each `Fx32<F>`: is the largest magnitude, intermediates included, below
  `2^(31-F)`? Is the reasoning written next to the type?
- For each value that goes to binary and returns: does `2^F > 10^D` hold
  (`2^F >= 2 * 10^D` with a directed conversion)?
- Is a 64-bit type used only where 32 bits cannot hold both range and round
  trip?

## Roundings

- Is each change of base needed? A value should cross once each way.
- Is there a product or quotient followed by a rescale that `checked_mul_to` or
  `checked_div_to` would do in one rounding?
- Is an exact operation (a product by an integer) done after a rounded one, when
  doing it before would avoid amplifying the error?
- Does each rounding mode have a reason: unbiased inside, directed for a limit,
  specified for an output?
- Is the total error bound of the result stated in a comment, with the roundings
  counted?

## Overflow and faults

- Is there an `unwrap`, `expect`, or indexing on a computed value? There should
  be none.
- Is each `None` handled or propagated, and is the case it stands for named (a
  zero divisor, a result out of range, an input outside a domain)?
- Is `saturating_` used only where the clamped value is right to act on?
- Is an invalid signal (`NotAvailable`, `Error`, `OutOfRange`) handled without
  inventing a value?

## Cost

- Is a division, a root, a transcendental function or a change of base inside a
  loop when it could be outside?
- Is `checked_pow` used with an exponent that is an integer?
- Is a run-time divisor constant across the loop, so that one reciprocal would
  do, within the error budget?

## Things that do not exist

Do not write them: `+`, `-`, `*`, `/` on these types; `From` or `as` between the
types; a `Display` on `Fx32` (use `display::<DIGITS>(mode)`); a float anywhere,
unless the `float` feature is enabled on purpose for a boundary with float code.
