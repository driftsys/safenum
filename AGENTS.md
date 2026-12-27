# AGENTS.md

Instructions for AI coding agents working in this repository.

## Project

`safenum` — exact fixed-point arithmetic for safety-critical systems. Sibling of
[`safeio`](https://github.com/driftsys/safeio).

Rust 2024, `no_std`, no dependency by default, no `unsafe`, no floating-point
operation, no panic in the public API. The only dependencies are optional, each
behind a feature that is off by default: `defmt` (`src/defmt.rs`) and `serde`
(`src/serde.rs`); a new one follows that model and keeps the recipes that use
`--all-features` passing. Two types (`Dec32<D>` decimal, `Fx32<F>` binary) and
explicit, bounded conversions between them, with 64-bit companions (`Dec64<D>`,
`Fx64<F>`) that round through the 128-bit kernels of `src/int128.rs` and the
reciprocal divisions of `src/convert.rs`. Every rounding operation takes a
`Rounding` mode and goes through the rounding kernels of `src/convert.rs`
(`div_round`, `div_round_pos`, `shr_round`, `sqrt_round` for the square root,
`interp_round` for interpolation). The faithful functions (`src/exp.rs`,
`src/log.rs`, `src/pow.rs`, `src/trig.rs`, `src/atan.rs`) round through the wide
shift of `src/wide.rs`, with the error bound of their kernel.

Rules that hold for every change:

- No implicit change of base, and no `+`/`-`/`*` operator impls. Overflow is
  `checked_*` (returns `None`) or `saturating_*` (clamps); name every fallible
  operation with one of the two prefixes. A constructor that refuses invalid
  parameters is the exception: it is named `new` and returns an `Option`, as in
  the standard library.
- No panic path in the compiled code, not only no reachable panic:
  `just no-panic` fails on a `/`, `%`, `ilog` or index whose operand the
  compiler cannot see is valid. Use the checked form, `div_nz` or `at` from
  `src/convert.rs`, and add a new public operation to `checks/no-panic`.
- No cast that can lose value without its reason, in library code: clippy denies
  `cast_possible_truncation`, `cast_sign_loss` and `cast_possible_wrap`. Narrow
  with `to_i32` (`src/convert.rs`) or a type's `from_wide`, which test the
  range; reinterpret a sign with `cast_signed` or `cast_unsigned`, or take
  `unsigned_abs` of a value known not to be negative; where a plain `as` is
  right, put `#[expect(clippy::..., reason = "...")]` on the statement, with the
  bound that makes it lossless. An `allow` or `expect` without a `reason` is
  itself denied.
- No operator that can overflow without its reason, in library code: clippy
  denies `arithmetic_side_effects`. A function whose `+`, `-`, `*`, `/`, `%` or
  negation is flagged carries one
  `#[expect(clippy::arithmetic_side_effects, reason = "...")]` that states the
  bound of every flagged operation in it, or uses the `checked_`, `saturating_`
  or `wrapping_` form. A reason that rests on what the callers pass says so.
- The `float` feature (`src/float.rs`) converts from and to the bits of a float
  with integer operations only. It is the one place where `f32` and `f64`
  appear; `just no-panic` fails if a soft-float routine is linked.
- Six rounding modes. A new rounding path is tested with a table that has one
  column per mode.
- A new or changed operation needs, in the same change: hand-computed unit tests
  in its module, an oracle test (`tests/oracle_*.rs`), a grid test over the
  parameter ranges (`tests/grid_*.rs`), a Kani harness (`proofs/mod.rs`), and
  its entry in `docs/reference/` (which names those tests).
- A new function of one argument also gets its row in the comparison harness
  (`checks/compare`, described in `docs/guide/reference-libraries.md`): the
  accuracy against CORE-MATH, and the speed against CMSIS-DSP where it has the
  function. The two C libraries are references of the harness, never a
  dependency of the crate.
- The oracle and grid tests are one file per topic (`arith`, `convert`, `roots`,
  `text`, `signal`, `functions`, `wide`, `wide_functions`, `float`): add a test
  to the file of its topic, not to a new catch-all. Each file is its own test
  binary; keep each one small, because the mutation job compiles one per CPU at
  a time and a runner has 16 GB. Helpers used by several files live in
  `tests/common/strategy.rs` (oracle) and `tests/common/grid.rs` (grid).
- Add Kani harnesses per parameter combination actually used, not per possible
  combination. List every harness in `docs/guide/proofs.md`, with its input
  domain.
- `docs/` is an mdBook (`just book`). `docs/math/` states and proves the
  properties; keep it in step with the code. Maths uses MathJax with the
  delimiters `\\( \\)` and `\\[ \\]`; inside them avoid `\,`, `\{`, `\|` and
  `*`, which Markdown consumes. Rust blocks in the book are doctests.

## Build commands

```bash
just            # list recipes
just fmt        # prim + cargo fmt, in place
just build      # full local gate (toolchain, prim, fmt, compile, test, clippy, no_std, shellcheck, CI scope test)
just test-32    # the test suite on 32-bit x86, natively (needs gcc-multilib)
just test-be    # the test suite on big-endian s390x, under qemu (needs the s390x cross toolchain)
just test-arm   # the test suite on ARMv7 soft-float, under qemu (needs the ARM cross toolchain)
just msrv       # build and test with the oldest supported compiler (Cargo.toml rust-version)
just semver     # public interface against the last published version (needs cargo-semver-checks)
just coverage-check  # uncovered lines of library code against checks/coverage/uncovered.txt (needs cargo-llvm-cov)
just fuzz arith 600  # one fuzz target of checks/fuzz against the reference model, for 600 s (needs nightly and cargo-fuzz)
just no-panic   # link check: no panic path in the public operations (part of `just build`)
just no-fmt     # link check: `checked_text` does not link core::fmt (part of `just build`)
just insn-count # instructions each operation executes on the target (needs qemu-arm)
just insn-count-check  # the same, compared with checks/insn-count/counts.txt (run in CI)
just cycles     # cycles each operation takes on one core of an ARM Android device (needs adb and a device; by hand only)
just compare-accuracy  # largest error of each function against CORE-MATH, and of CMSIS-DSP (needs a C compiler)
just compare-speed  # instructions of a function and of its CMSIS-DSP counterpart (needs clang and qemu-arm)
just compare-check  # the two reports, compared with checks/compare/*.txt (run in CI)
just consts-check  # the numbers of src/consts.rs against checks/consts/gen.py (needs python3 and mpmath; run in CI)
just kani       # Kani proof harnesses (needs cargo-kani)
just kani-shard 0 4  # one part of them, as CI runs them side by side (needs jq)
just mutants    # mutation testing: no mutant of src/ may survive (needs cargo-mutants); two passes, see checks/mutants/run.sh
just mutants-diff  # the same, for the lines changed since main (what CI runs on a PR)
just book       # build the book into target/book (needs mdbook)
just verify     # commit-message lint + full gate — run before opening a PR
just release    # git-std bump (changelog + tag) on a clean, CI-green main
just publish    # the current version to crates.io, from its tag; nothing if it is there (--dry-run: no upload)
```

CI (`.github/workflows/ci.yml`) runs only `just` recipes. On a pull request the
mutation job tests the mutants of the changed lines only; the full run happens
on `main`, cut into 48 parallel parts (`just mutants-shard`). The Kani harnesses
run in four parallel parts (`just kani-shard`). CI skips what a change cannot
affect (`just ci-scope`): add a new file there only if no build, test or proof
reads it.

## Workflow

- Conventional Commits, enforced by the `commit-msg` hook (`git std lint`) with
  the scopes in `.git-std.toml`.
- `CHANGELOG.md` is generated by git-std. Never edit it by hand.
- Releases are cut by the `release` workflow (run by hand on `main`): it runs
  `just release`, pushes the release commit and its tag, and runs
  `just publish`. Its `publish-current` action publishes a version that was
  tagged and not published.
- A breaking change, as `docs/guide/stability.md` defines it (values, domains
  and bounds included), carries the `!` mark or a `BREAKING CHANGE:` footer in
  its commit; `just semver` refuses an unannounced change of a signature.
- Feature work on short-lived branches, merged via PR.

<!-- git-std:bootstrap -->

## Post-clone setup

Run `./bootstrap` after `git clone` or `git worktree add`.
