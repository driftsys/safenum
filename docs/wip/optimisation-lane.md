# safenum: optimisation lane for the 32-bit and 64-bit maths

Written 2026-12-18 on main `c8e80da`. Read AGENTS.md first; this file is the
brief for a fresh context.

## Goal

Lower the worst-case and mean instruction count of the mathematical functions on
the 32-bit target (`thumbv7em-none-eabi`), on all four types. The user's case: a
synchronous model compiler (SCADE-like, GRust) generates code against this
library, so the worst case of each call is what bounds a cycle.

## Rules of the lane

- Epic #80: measure first; no result changes; the worst case counts (a change
  that shortens the mean and lengthens the worst case is refused); the target
  build is the evidence.
- AGENTS.md in full. Per changed operation: unit tests with one column per
  rounding mode, oracle, grid, Kani harness listed in docs/guide/proofs.md,
  reference entry, no-panic entry, re-recorded counts, docs/guide/cost.md and
  docs/math/ in step.
- No software or bit-serial 128-bit division; divisions of 128 bits go through
  `Reciprocal` / `div_round_wide_run`.
- One draft pull request per step, on `claude/<topic>` from current main, never
  stacked. Shared files (src/convert.rs, src/rounding.rs, justfile, ci.yml,
  AGENTS.md) get their own small pull request.
- Before pushing: `just verify`, `just no-panic`, `just insn-count-check`,
  `just coverage-check`, `just mutants-diff`, the Kani harnesses touched. No
  missed mutant.
- No force-push; merge main in. Never merge without the user's word for that
  pull request.
- Files: this lane now covers the 32-bit maths kernels too (src/pow.rs,
  src/exp.rs, src/log.rs, src/trig.rs, src/atan.rs, src/wide.rs) as well as the
  64-bit ones. Confirmed by the user on 2026-12-18: "as long as we don't take
  too much of a risk on precision yes we can edit both 32 and 64 code". Still
  not src/dec.rs, src/fx.rs or the text code.

## Precision

The user's condition is no real risk on precision. Steps 0 to 5 must leave every
result bit-identical: prove it per step with the oracle, the grid and a
differential run of old against new before the old code is removed. Step 6
changes values and stays out until the user asks for it by name.

## Where the time goes (instructions per call, mean; profile of 2026-12-18)

| Function                                 | Mean / worst recorded       | Main costs                                                     |
| ---------------------------------------- | --------------------------- | -------------------------------------------------------------- |
| fx32_pow, dec32_pow                      | 1921 / 3045, 1976 / 3102    | `U128::mul_shr` 1055; `pow` 245; `log2_wide` 213               |
| any pow, exponent 1/2 (not in the table) | 5400 to 7900 / 6200 to 8450 | `root`: bit-by-bit exact-root search, run twice                |
| fx32_atan2                               | 1332 / 1818                 | software 64-bit division about 420; `mul_shr` 302; `small` 269 |
| fx64_atan2                               | 1345 / 1956                 | `small` 350; `ratio` 252; `atan2` 250; `first_octant` 189      |
| fx64_sin, fx64_cos                       | 1083 / 1129                 | `series` 630; `interval` 188                                   |
| fx64_exp                                 | 944 / 993                   | `exp2_frac` 447; `exp2_magnitude` 185                          |
| fx64_pow                                 | 1773 / 1880                 | `exp2_frac` 440; `series` 393; `pow` 249; `away_from_one` 225  |
| fx64_ln                                  | 691 / 719                   | `log2_int` 383                                                 |
| fx32_sin                                 | 613 / 795                   | `trig::magnitude` 347; `mul_shr` 109                           |
| fx32_ln                                  | 540 / 625                   | `log2_int` 306                                                 |
| fx32_exp                                 | 337 / 510                   | already cheap; `shr_round` 114                                 |

## Steps, in order

### 0. Make the table tell the truth (harness only)

The recorded worst case is only as good as the 64 inputs. Add rows for inputs
that are common and take a costlier path, starting with the known one: exponents
1/2, 3/4 and 1/10 for the four powers. Then audit each function for other
data-dependent paths (exact-case searches in `powi_exact` and `pow`, range
reduction near multiples of pi/2, arguments beside one for the logarithm, atan2
on the axes and the diagonal) and add a row where one is found. Update
docs/guide/cost.md. Evidence: the new rows. No library change. Do this first so
every later step is judged against the real worst case.

### 1. Exact-root search of the fractional power (both widths, no result change)

`root` in src/pow64.rs and src/pow.rs.

- Stop after the first root that fails.
- Start the search at bit length of the value divided by `b`, not at the top of
  the word.
- Binary types: the denominator is a power of two; its root is a shift, or
  absent when the exponent of two is not a multiple of `b`.
- `b = 2`: use the existing integer square root.
- Consider a cheap necessary test before any search (trailing zeros of the value
  divisible by `b`). Expected: x^0.5 from about 8000 to near the general case
  (about 1900). Largest single win on the worst case.

### 2. The 32-bit fractional power: port the 64-bit rework (no result change)

`mul_shr` is 55% of `fx32_pow`. Pull request 131 restructured the 64-bit power
(logarithm by `away_from_one` and `series`, exponential by `exp2_frac`); the
32-bit one still runs the older scheme of many 256-bit products. Port the
scheme, or share the kernel if the 64-bit one at reduced width meets the 32-bit
bound. Results must stay bit-identical: verify with the oracle, the grid and a
differential run against the present function before removing it. Expected:
worst case from about 3050 toward 1900.

### 3. The 32-bit arctangent: remove the software divisions (no result change)

About 420 of 1332 instructions are `__udivmoddi4`. Replace with a reciprocal (as
the 64-bit quotients do) or a division of a shape the target has in hardware (32
by 32). Bound stated in docs/math/ before use.

### 4. Sine and cosine

- 64-bit: `series` is 58% of the call. Look for shared work between the sine and
  cosine polynomials, Estrin-style evaluation that keeps the same rounding, and
  products that do not need both limbs.
- 32-bit: `trig::magnitude` at 347 is the range reduction; check whether it
  divides or multiplies by a wide constant more than needed. Only if the result
  stays bit-identical; otherwise it belongs to step 6.

### 5. Exponential and logarithm on 64 bits

`exp2_frac` (447) and `log2_int` (383). Same search as step 4: fewer limb
products at the same bound. These kernels also feed the powers, so a gain here
is counted twice there.

### 6. Reduced-precision kernels (changes results within the faithful bound; needs the user's explicit go-ahead)

Issue #79 for the 32-bit types, and a sibling story to write for the 64-bit
types: a shorter kernel chosen at compile time from `F` or `D` when the format
needs fewer guard bits. This is where the remaining large gains are for small
formats, but it is a breaking change of values under docs/guide/stability.md and
conflicts with "no result changes" unless the user accepts it for these stories.
Do not start without that word.

### 7. Cycle counts on a real core (#21)

Everything above is counted in instructions under qemu. For a claim about
cycles, #21 (Cortex-R, PMU counter) is still open. Outside this lane unless the
user assigns it; say so in each report.

## What each pull request reports

What changed; the counts before and after (mean and worst case, including the
rows of step 0); tests, harnesses with their input domains, mutation result;
what is not proved; decisions left to the user.

## State at the time of writing

- Lane stories #63, #78, #82, #65: merged, ticked on #86 and in their epics,
  closed. No open pull request of this lane. Last merged: 137 (128-bit square
  root with two divisions), 147 (64-bit power rows on a positive base).
- Local checkout /home/user/safenum is on the merged branch
  `claude/wide-sqrt-perf`, clean. Branch from `origin/main`.
- tests/oracle.rs and tests/grid.rs were split per topic by #146: check the
  layout before adding tests.
- Leftover remote branches the session cannot delete: `claude/wide-pow-holding`,
  `claude/euclid-coverage`, `claude/insn-count-pow-inputs`.

## Practical notes

- Pull request events do not wake a session (the Claude GitHub App is not
  installed on the repository): poll
  `gh api "repos/driftsys/safenum/commits/<sha>/check-runs?per_page=100&page=N"`.
  CI takes one to three hours; a job lost to a runner is rerun once after the
  run ends.
- Merge: `gh api -X POST repos/driftsys/safenum/pulls/N/ccr/ready_for_review`,
  then
  `gh api -X PUT repos/driftsys/safenum/pulls/N/merge -f merge_method=squash -f sha=<full sha> -f commit_title="<title> (#N)"`.
- Per-call counts: `just insn-count` leaves checks/insn-count/target/trace.log;
  counting lines between two `mark` symbols gives one call; grouping by the last
  field gives the cost per internal function.
- Scratch programs: do not `rm -rf examples`; that directory holds tracked
  files.
- One heavy job at a time on this machine (4 cores); delete old target/ and
  mutants output before a long run.
