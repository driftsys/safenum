# justfile — the one definition of every gate. CI (.github/workflows/ci.yml)
# runs these recipes and holds no copy of any gate command.

set shell := ["bash", "-euo", "pipefail", "-c"]
# On Windows "bash" can resolve to the WSL stub; Git Bash ships sh.exe.
set windows-shell := ["sh", "-eu", "-c"]

# The bare-metal target used to prove the crate builds without std.
no_std_target := "thumbv7em-none-eabi"
# A second bare-metal target, with software floating point: ARMv7-R.
no_std_target_r := "armv7r-none-eabi"
# The oldest supported compiler: the `rust-version` of Cargo.toml.
msrv := "1.88.0"

# List recipes.
[private]
default:
    @just --list

# Reformat the connective tissue (prim) and Rust (cargo fmt) in place.
fmt:
    prim .
    cargo fmt --all
    cargo fmt --all --manifest-path checks/no-panic/Cargo.toml
    cargo fmt --all --manifest-path checks/insn-count/Cargo.toml
    rustfmt --edition 2024 checks/insn-count/src/operations.rs
    cargo fmt --all --manifest-path checks/cycles/Cargo.toml
    cargo fmt --all --manifest-path checks/compare/accuracy/Cargo.toml
    cargo fmt --all --manifest-path checks/compare/speed/Cargo.toml
    cargo fmt --all --manifest-path checks/no-fmt/Cargo.toml
    cargo fmt --all --manifest-path checks/fuzz/Cargo.toml

# Connective-tissue gate, no writes: prim formatting + floor lint.
check:
    prim fmt --check .
    prim lint .

# Rust formatting gate, no writes.
fmt-check:
    cargo fmt --all --check
    cargo fmt --all --check --manifest-path checks/no-panic/Cargo.toml
    cargo fmt --all --check --manifest-path checks/insn-count/Cargo.toml
    rustfmt --edition 2024 --check checks/insn-count/src/operations.rs
    cargo fmt --all --check --manifest-path checks/cycles/Cargo.toml
    cargo fmt --all --check --manifest-path checks/compare/accuracy/Cargo.toml
    cargo fmt --all --check --manifest-path checks/compare/speed/Cargo.toml
    cargo fmt --all --check --manifest-path checks/no-fmt/Cargo.toml
    cargo fmt --all --check --manifest-path checks/fuzz/Cargo.toml

# Clippy with warnings denied, without and with the optional features.
lint:
    cargo clippy --all-targets --locked -- -D warnings
    cargo clippy --all-targets --locked --all-features -- -D warnings

# Compile; --locked refuses to rewrite a stale Cargo.lock.
compile:
    cargo build --locked
    cargo build --locked --all-features

# Run the test suite (proptest oracle, exhaustive small-range checks, doctests).
test:
    cargo test --all --locked --all-features

# The test suite on a 32-bit target, run natively: a `usize` of 32 bits and
# 64-bit arithmetic in software (needs gcc-multilib). Built with optimisation,
# as `test-arm` is; overflow checks and debug assertions stay on.
test-32:
    rustup target add i686-unknown-linux-gnu
    CARGO_PROFILE_DEV_OPT_LEVEL=2 \
        cargo test --all --locked --target i686-unknown-linux-gnu

# The test suite on a big-endian target, s390x, under qemu-s390x (needs
# gcc-s390x-linux-gnu, libc6-dev-s390x-cross and qemu-user). Built with
# optimisation, as `test-arm` is: the run under emulation is several times
# shorter; overflow checks and debug assertions stay on.
test-be:
    rustup target add s390x-unknown-linux-gnu
    CARGO_PROFILE_DEV_OPT_LEVEL=2 \
    CARGO_TARGET_S390X_UNKNOWN_LINUX_GNU_LINKER=s390x-linux-gnu-gcc \
    CARGO_TARGET_S390X_UNKNOWN_LINUX_GNU_RUNNER="qemu-s390x -L /usr/s390x-linux-gnu" \
        cargo test --all --locked --target s390x-unknown-linux-gnu

# The test suite on the instruction set of the target: ARMv7 with software
# floating point, as `armv7r-none-eabi`, but with the Linux run-time that the
# test harness needs, under qemu-arm (needs gcc-arm-linux-gnueabi,
# libc6-dev-armel-cross and qemu-user). Built with optimisation, which halves
# the run under emulation; overflow checks and debug assertions stay on.
test-arm:
    rustup target add armv7-unknown-linux-gnueabi
    CARGO_PROFILE_DEV_OPT_LEVEL=2 \
    CARGO_TARGET_ARMV7_UNKNOWN_LINUX_GNUEABI_LINKER=arm-linux-gnueabi-gcc \
    CARGO_TARGET_ARMV7_UNKNOWN_LINUX_GNUEABI_RUNNER="qemu-arm -L /usr/arm-linux-gnueabi" \
        cargo test --all --locked --target armv7-unknown-linux-gnueabi

# Build for the bare-metal targets (Cortex-M4 and Cortex-R, both without a
# floating-point unit): fails if anything pulls in std.
no-std:
    rustup target add {{ no_std_target }} {{ no_std_target_r }}
    cargo build --locked --target {{ no_std_target }}
    cargo build --locked --all-features --target {{ no_std_target }}
    cargo build --locked --target {{ no_std_target_r }}
    cargo build --locked --all-features --target {{ no_std_target_r }}

# Build and test with the oldest supported compiler, which must be the
# `rust-version` that Cargo.toml declares.
msrv:
    #!/usr/bin/env bash
    set -euo pipefail
    declared="$(sed -n 's/^rust-version[[:space:]]*=[[:space:]]*"\([^"]*\)".*/\1/p' Cargo.toml)"
    if [ "{{ msrv }}" != "$declared.0" ]; then
        echo "msrv: the justfile tests {{ msrv }}, Cargo.toml declares '$declared'" >&2
        exit 1
    fi
    rustup toolchain install {{ msrv }} --profile minimal
    cargo +{{ msrv }} test --all --locked --all-features

# Line coverage of the library code by the whole test suite (needs
# cargo-llvm-cov and the llvm-tools-preview component). Prints the table of
# the tool, then the uncovered lines of library code as `file | text | count`:
# by their text and not their number, so that the list does not move when
# lines are added above. Test modules are left out.
coverage:
    #!/usr/bin/env bash
    set -euo pipefail
    report="$(mktemp)"
    trap 'rm -f "$report"' EXIT
    cargo llvm-cov --all-features --locked --show-missing-lines >"$report" 2>&1 \
        || { cat "$report" >&2; exit 1; }
    sed -n '/^Filename/,/^TOTAL/p' "$report" >&2
    sed -n '/^Uncovered Lines:/,$p' "$report" | grep -E '^/.*/src/[a-z0-9_]+\.rs: ' \
        | while IFS=: read -r path lines; do
            file="src/$(basename "$path")"
            tests="$(grep -n '^#\[cfg(test)\]' "$file" | head -1 | cut -d: -f1)"
            # An entry is a line or a range of lines, `175-178`.
            for entry in ${lines//,/ }; do
                for line in $(seq "${entry%-*}" "${entry#*-}"); do
                    if [ -z "$tests" ] || [ "$line" -lt "$tests" ]; then
                        printf '%s | %s\n' "$file" "$(sed -n "${line}p" "$file" | sed -E 's/^ +//; s/ +$//')"
                    fi
                done
            done
        done | sort | uniq -c | awk '{ n = $1; $1 = ""; sub(/^ /, ""); print $0 " | " n }'

# The same, compared with checks/coverage/uncovered.txt: a line of library
# code that no test runs must be listed there, and docs/guide/verification.md
# says why each kind of line is. Record a change with
# `just coverage > checks/coverage/uncovered.txt`.
coverage-check:
    #!/usr/bin/env bash
    set -euo pipefail
    now="$(mktemp)"
    trap 'rm -f "$now"' EXIT
    just coverage >"$now"
    if ! diff -u checks/coverage/uncovered.txt "$now"; then
        echo "coverage-check: the uncovered lines of library code changed (see above)." >&2
        echo "Cover the new line with a test, or record it and give its reason." >&2
        exit 1
    fi
    echo "coverage-check: the uncovered lines are the recorded ones ($(wc -l <"$now") kinds)."

# Compare the public interface with the last published version and fail on a
# breaking change that no commit announces. A commit since the last release tag
# that carries the `!` mark or a `BREAKING CHANGE:` footer announces one: the
# release tool then raises the version accordingly, and the check has nothing
# left to refuse. Needs cargo-semver-checks and the tags of the repository.
semver: toolchain-check
    #!/usr/bin/env bash
    set -euo pipefail
    version="$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -n 1)"
    last="$(git describe --tags --abbrev=0 --match 'v*')"
    announced="$(git log "$last..HEAD" --format='%s%n%b' \
        | grep -cE '^[a-z]+(\([a-z0-9-]+\))?!: |^BREAKING[ -]CHANGE: ' || true)"
    if [ "$announced" != 0 ]; then
        echo "semver: $announced commit(s) since $last announce a breaking change; nothing to refuse"
        exit 0
    fi
    # The version in Cargo.toml only moves at a release: until then the change
    # is checked as the next compatible release of the last tagged version.
    # The baseline is the tag itself, not the registry: a version can be
    # tagged before it is published.
    cargo semver-checks --baseline-rev "$last" --release-type minor
    echo "semver: no breaking change since $last (Cargo.toml: $version)"

# Panic-freedom: checks/no-panic calls every public operation and links for
# the bare-metal target only if no panic path is left in them, at the default
# optimisation level and at the one for size. The last build adds a
# deliberate panic and must fail: it shows that the check can still fail.
no-panic:
    #!/usr/bin/env bash
    set -euo pipefail
    rustup target add {{ no_std_target }}
    cd checks/no-panic
    cargo build --release --locked --target {{ no_std_target }}
    CARGO_PROFILE_RELEASE_OPT_LEVEL=s cargo build --release --locked --target {{ no_std_target }}
    if cargo build --release --locked --target {{ no_std_target }} --features canary 2>/dev/null; then
        echo "no-panic: the build with a deliberate panic linked: the check cannot fail" >&2
        exit 1
    fi
    # The float conversions are built from the bits: no routine of the
    # soft-float library may be linked, even with the `float` feature on.
    soft="$(readelf -Ws "target/{{ no_std_target }}/release/no-panic" \
        | grep -E '__aeabi_[fd]|__aeabi_u?[il]2[fd]|__(add|sub|mul|div|fix|float|extend|trunc)[a-z]*[sd]f' || true)"
    if [ -n "$soft" ]; then
        echo "no-panic: floating-point routines are linked:" >&2
        echo "$soft" >&2
        exit 1
    fi
    echo "no-panic: no panic path in the public operations, and no floating-point routine."

# No formatting machinery: checks/no-fmt writes decimal text into a byte
# buffer with `checked_text` and must not contain a symbol of `core::fmt`, at
# the default optimisation level and at the one for size. A last build calls
# `Display` and must contain one: it shows that the check can still fail.
no-fmt:
    checks/no-fmt/check.sh {{ no_std_target }}

# Instruction counts: checks/insn-count runs each operation on 64 fixed
# inputs for the bare-metal target, under qemu-arm, which logs every
# instruction it executes; the table gives the fewest, the mean and the most
# per call (needs qemu-arm, from the qemu-user package).
insn-count:
    #!/usr/bin/env bash
    set -euo pipefail
    rustup target add {{ no_std_target }} >&2
    cd checks/insn-count
    cargo build --release --locked --target {{ no_std_target }} >&2
    qemu-arm -cpu max -one-insn-per-tb -d exec,nochain -D target/trace.log \
        target/{{ no_std_target }}/release/insn-count
    awk -f count.awk target/trace.log

# Fail when the counts differ from the recorded table. After a change that
# is meant to move them, record the new table: `just insn-count >
# checks/insn-count/counts.txt`.
insn-count-check:
    #!/usr/bin/env bash
    set -euo pipefail
    if ! just insn-count | diff -u checks/insn-count/counts.txt -; then
        echo "insn-count-check: the counts differ from checks/insn-count/counts.txt" >&2
        exit 1
    fi
    echo "insn-count-check: the counts match the recorded table."

# Compile checks/cycles, which no other recipe builds: a change of the library
# that breaks it then shows without a device. A linker warning is an error: a
# program without its entry point links with a warning only.
cycles-build:
    rustup target add {{ no_std_target }}
    RUSTFLAGS="-C link-arg=--fatal-warnings" \
        cargo build --release --locked --target {{ no_std_target }} \
        --manifest-path checks/cycles/Cargo.toml

# Cycle counts on an ARM Android device: checks/cycles runs the operations of
# `insn-count` on its inputs, on one core, and reads the hardware counters.
# Fails when a mean instruction count is more than 16 away from
# checks/insn-count/counts.txt: the program then did not measure what the table
# measures. Run by hand, never in CI (needs adb and one authorized device that
# runs 32-bit programs and lets the shell open the counters; with several, set
# ANDROID_SERIAL). The result holds for that core only: record it with
# `just cycles 0 > checks/cycles/<device>-core0.txt`.
cycles core="0": cycles-build
    #!/usr/bin/env bash
    set -euo pipefail
    library="$(git log -1 --format=%h -- src)"
    if [ -n "$(git status --porcelain -- src)" ]; then library="$library, modified"; fi
    model="$(adb shell getprop ro.product.model)"
    soc="$(adb shell getprop ro.soc.model)"
    part="$(adb shell cat /proc/cpuinfo \
        | awk -v core="{{ core }}" '/^processor/ { n = $3 } /^CPU part/ && n == core { print $4 }')"
    if [ -z "$model" ] || [ -z "$part" ]; then
        echo "cycles: the device has no core {{ core }}, or did not answer" >&2
        exit 1
    fi
    remote=/data/local/tmp/safenum-cycles
    table="$(mktemp)"
    trap 'rm -f "$table"; adb shell rm -f "$remote"' EXIT
    adb push "checks/cycles/target/{{ no_std_target }}/release/cycles" "$remote" >&2
    adb shell chmod 755 "$remote"
    adb shell taskset "$(printf '%x' $((1 << {{ core }})))" "$remote" >"$table"
    awk '
        FNR == 1 { file++ }
        file == 1 { if (FNR > 1) { want[$1] = $3; missing++ }; next }
        FNR > 2 && $1 in want {
            missing--
            gap = $2 - want[$1]
            if (gap > 16 || gap < -16) { print "cycles: " $1 ": " $2 " instructions, the table has " want[$1]; bad = 1 }
        }
        END { if (missing) { print "cycles: " missing " rows are missing"; bad = 1 }; exit bad }
    ' checks/insn-count/counts.txt "$table" >&2
    echo "library: $library (last commit of src/)"
    echo "device: $model, $soc"
    echo "core: {{ core }}, CPU part $part"
    echo
    cat "$table"

# The C library of the comparison harness (checks/compare): CMSIS-DSP and the
# CMSIS headers it includes, at fixed commits. They are fetched into
# checks/compare/target, used by the harness only, and never a dependency of
# the crate.
cmsis_dsp_commit := "d5717e454fec0337bef114a21f1d2d01d74f2701" # v1.16.2
cmsis_core_commit := "b0bbb0423b278ca632cfe1474eb227961d835fd2" # CMSIS 6.1.0

# Fetch the two checkouts, once. A commit is asked for by its id, so what
# arrives is what was reviewed.
compare-fetch:
    #!/usr/bin/env bash
    set -euo pipefail
    fetch() {
        dir="checks/compare/target/$1"
        if [ "$(git -C "$dir" rev-parse HEAD 2>/dev/null)" = "$3" ]; then return; fi
        rm -rf "$dir"
        git init --quiet "$dir"
        git -C "$dir" fetch --quiet --depth 1 "$2" "$3"
        git -C "$dir" -c advice.detachedHead=false checkout --quiet FETCH_HEAD
    }
    fetch cmsis-dsp https://github.com/ARM-software/CMSIS-DSP.git {{ cmsis_dsp_commit }} >&2
    fetch cmsis-core https://github.com/ARM-software/CMSIS_6.git {{ cmsis_core_commit }} >&2

# Accuracy against a correctly rounded reference: checks/compare/accuracy
# runs each function on a set of inputs, in the six rounding modes, and gives
# its largest distance to the value of CORE-MATH, in steps; it fails when a
# distance exceeds the precision contract. The functions of CMSIS-DSP are
# measured the same way. Pass `--bits 32` for every 32-bit input (minutes to
# an hour per function), and names to run some rows only (needs a C
# compiler).
[positional-arguments]
compare-accuracy *ARGS: compare-fetch
    #!/usr/bin/env bash
    set -euo pipefail
    CMSIS_DSP="$PWD/checks/compare/target/cmsis-dsp"
    export CMSIS_DSP
    cd checks/compare/accuracy
    cargo build --release --locked >&2
    # The arguments as they were given: a row name holds `<` and `>`.
    target/release/accuracy "$@"

# Speed against CMSIS-DSP: checks/compare/speed runs a function of the crate
# and the matching C function on the same 64 inputs, for the bare-metal
# target, and counts the instructions of each as `insn-count` does (needs
# clang and qemu-arm).
compare-speed: compare-fetch
    #!/usr/bin/env bash
    set -euo pipefail
    rustup target add {{ no_std_target }} >&2
    CMSIS_DSP="$PWD/checks/compare/target/cmsis-dsp"
    CMSIS_CORE="$PWD/checks/compare/target/cmsis-core"
    export CMSIS_DSP CMSIS_CORE
    cd checks/compare/speed
    cargo build --release --locked --target {{ no_std_target }} >&2
    qemu-arm -cpu max -one-insn-per-tb -d exec,nochain -D target/trace.log \
        target/{{ no_std_target }}/release/speed
    awk -f ../../insn-count/count.awk target/trace.log

# Fail when the two reports differ from the recorded ones. The rows of
# CMSIS-DSP in the speed report are left out of the comparison: they count
# the code of the C compiler, which moves with the version of clang on the
# machine. After a change that is meant to move the reports, record them
# again: `just compare-accuracy > checks/compare/accuracy.txt` and `just
# compare-speed > checks/compare/speed.txt`.
compare-check:
    #!/usr/bin/env bash
    set -euo pipefail
    for report in accuracy speed; do
        if ! just "compare-$report" | grep -v '^cmsis_' \
            | diff -u <(grep -v '^cmsis_' "checks/compare/$report.txt") -; then
            echo "compare-check: the $report report differs from checks/compare/$report.txt" >&2
            exit 1
        fi
    done
    echo "compare-check: the two reports match the recorded ones."

# The numbers of src/consts.rs and src/angle.rs, computed again:
# checks/consts/gen.py derives each constant with 250 digits and compares the
# stored bits and the 37-digit reference of the unit tests with what it finds;
# for the factors of the angle conversions it also checks that they round
# every product correctly (needs python3 and mpmath).
consts-check:
    python3 checks/consts/gen.py --check

# The fuzz targets of checks/fuzz, one per operation family.
fuzz_targets := "convert arith functions wide text"

# The nightly toolchain that builds the fuzz targets (cargo-fuzz needs one).
fuzz_toolchain := "nightly-2026-08-21"

# Differential fuzzing: run one target of checks/fuzz for a number of seconds
# against the exact reference model, starting from the recorded corpus
# (checks/fuzz/corpus/<target>.txt, one input per line in hexadecimal). Fails
# on a difference or a panic, and leaves the input in checks/fuzz/artifacts.
# Needs cargo-fuzz and the nightly toolchain named above.
fuzz target seconds="60":
    #!/usr/bin/env bash
    set -euo pipefail
    just fuzz-unpack "{{ target }}"
    cargo "+{{ fuzz_toolchain }}" fuzz run --fuzz-dir checks/fuzz "{{ target }}" -- \
        -max_total_time="{{ seconds }}" -max_len=64 -print_final_stats=1

# Compile the fuzz targets with the pinned toolchain, without running them: a
# change of the reference model or of an operation must not break them unseen.
fuzz-check:
    cargo check --locked --manifest-path checks/fuzz/Cargo.toml

# Every fuzz target in turn, each for the same number of seconds.
fuzz-all seconds="60":
    #!/usr/bin/env bash
    set -euo pipefail
    for target in {{ fuzz_targets }}; do
        just fuzz "$target" "{{ seconds }}"
    done

# Write the recorded corpus of a fuzz target as files, beside what a run left.
fuzz-unpack target:
    #!/usr/bin/env bash
    set -euo pipefail
    dir="checks/fuzz/corpus/{{ target }}"
    mkdir -p "$dir"
    n=0
    while IFS= read -r line || [ -n "$line" ]; do
        n=$((n + 1))
        # shellcheck disable=SC2059  # the line is the format: \xHH escapes only
        printf "$(printf '%s' "$line" | sed 's/../\\x&/g')" >"$dir/recorded-$n"
    done <"checks/fuzz/corpus/{{ target }}.txt"

# Record the corpus of a fuzz target after a run: reduce it to the inputs that
# reach distinct code, and write them to checks/fuzz/corpus/<target>.txt.
fuzz-record target:
    #!/usr/bin/env bash
    set -euo pipefail
    cargo "+{{ fuzz_toolchain }}" fuzz cmin --fuzz-dir checks/fuzz "{{ target }}" -- -max_len=64
    for file in "checks/fuzz/corpus/{{ target }}"/*; do
        od -An -v -tx1 "$file" | tr -d ' \n'
        echo
    done | grep . | sort -u >"checks/fuzz/corpus/{{ target }}.txt"
    wc -l "checks/fuzz/corpus/{{ target }}.txt"

# Run the Kani proof harnesses in proofs/ (needs cargo-kani).
kani:
    cargo kani --all-features

# One part of the proofs: part `k` (from 0) of `n`. The harnesses are taken in
# the order of their names and dealt out in turn, so the parts together are
# `just kani`. CI runs them side by side: one slow harness then holds up its
# own part only (needs cargo-kani and jq).
kani-shard k n:
    #!/usr/bin/env bash
    set -euo pipefail
    # `cargo kani list` writes kani-list.json in the current directory.
    trap 'rm -f kani-list.json' EXIT
    # It does not read the unstable features that Cargo.toml turns on.
    cargo kani list -Z stubbing --format json >/dev/null
    mapfile -t all < <(jq -r '."standard-harnesses" | to_entries | map(.value[]) | sort | .[]' kani-list.json)
    [ "${#all[@]}" -gt 0 ] || { echo "kani-shard: found no harness" >&2; exit 1; }
    args=()
    for i in "${!all[@]}"; do
        if [ $((i % {{ n }})) -eq {{ k }} ]; then args+=(--harness "${all[$i]}"); fi
    done
    echo "kani-shard: part {{ k }} of {{ n }}: $((${#args[@]} / 2)) of ${#all[@]} harnesses"
    [ "${#args[@]}" -gt 0 ] || exit 0
    cargo kani --exact "${args[@]}"

# Mutation testing: every mutant of src/ must be caught by the tests
# (needs cargo-mutants). checks/mutants/run.sh runs it in two passes: the
# unit and oracle tests on every mutant, then the whole suite on the mutants
# they missed. The result is that of the whole suite on every mutant; the
# slow test files run only where they are needed.
mutants:
    checks/mutants/run.sh

# One part of the full run: part `k` (from 0) of `n`. CI runs the parts side
# by side on main; together they are `just mutants`. Mutant `i` goes to part
# `i % n`, so that each part gets mutants of every file and the parts take
# about the same time.
mutants-shard k n:
    checks/mutants/run.sh --shard {{k}}/{{n}} --sharding round-robin

# Mutation testing limited to the lines changed since `base`: the quick
# check for a pull request. The full run stays the reference on main.
# CI cuts it into parts `k` of `n`, as the full run.
mutants-diff base="main" k="0" n="1":
    mkdir -p target
    git diff "origin/{{base}}...HEAD" > target/mutants.diff
    checks/mutants/run.sh --in-diff target/mutants.diff --shard {{k}}/{{n}} --sharding round-robin

# Build the book into target/book (needs mdbook).
book:
    mdbook build

# Serve the book locally and rebuild on change.
book-serve:
    mdbook serve

# Lint the shell scripts.
shellcheck:
    shellcheck -x bootstrap .githooks/pre-push-gate.sh checks/no-fmt/check.sh checks/mutants/run.sh

# Fail when the running rustc is not the version rust-toolchain.toml pins.
toolchain-check:
    #!/usr/bin/env bash
    set -euo pipefail
    pinned="$(sed -n 's/^channel[[:space:]]*=[[:space:]]*"\([^"]*\)".*/\1/p' rust-toolchain.toml)"
    if ! printf '%s' "$pinned" | grep -qE '^[0-9]+\.[0-9]+\.[0-9]+$'; then
        echo "toolchain-check: rust-toolchain.toml must pin an exact version, got '$pinned'" >&2
        exit 1
    fi
    running="$(rustc --version | cut -d' ' -f2)"
    if [ "$running" != "$pinned" ]; then
        echo "toolchain-check: pinned $pinned, rustc reports $running" >&2
        echo "toolchain-check: install rustup or clear RUSTUP_TOOLCHAIN / rustup override" >&2
        exit 1
    fi
    echo "toolchain-check: rustc $running matches the pin."

# Lint commit messages not yet on origin/<base>.
lint-commits base="main":
    #!/usr/bin/env bash
    set -euo pipefail
    ref="origin/{{ base }}"
    if ! git rev-parse --verify --quiet "$ref" >/dev/null; then
        echo "lint-commits: $ref is missing — run 'git fetch origin'." >&2
        exit 1
    fi
    if [ -z "$(git rev-list -n 1 "$ref"..HEAD)" ]; then
        echo "lint-commits: no commits in $ref..HEAD — nothing to lint"
    else
        git std lint --range "$ref"..HEAD
    fi

# The full local gate. Kani runs separately (`just kani`) and in CI.
build: toolchain-check check fmt-check compile test lint no-std no-panic no-fmt cycles-build shellcheck ci-scope-test

# Fast gate run by the pre-push hook.
pre-push: lint-commits toolchain-check check fmt-check lint

# Commit-message lint plus the full gate. Run before opening a PR.
verify: lint-commits build

# Cut a release commit + tag locally with git-std (changelog, version bump).
# Requires a clean main equal to origin/main whose `ci` run passed. Pass
# git-std options, e.g. `just release --first-release`. Publish with
# `just release-push`.
release *ARGS: toolchain-check
    #!/usr/bin/env bash
    set -euo pipefail
    [ "$(git rev-parse --abbrev-ref HEAD)" = main ] || { echo "release: check out main first" >&2; exit 1; }
    [ -z "$(git status --porcelain)" ] || { echo "release: the working tree is not clean" >&2; exit 1; }
    git fetch origin main --quiet
    [ "$(git rev-parse HEAD)" = "$(git rev-parse origin/main)" ] || { echo "release: main is not equal to origin/main" >&2; exit 1; }
    just ci-passed "$(git rev-parse HEAD)"
    git std bump {{ ARGS }}
    cargo metadata --locked --format-version 1 >/dev/null
    echo "release: review the commit and tag, then run 'just release-push'"

# Fail unless the `ci` run of the push to main passed on this commit.
ci-passed commit:
    #!/usr/bin/env bash
    set -euo pipefail
    ci="$(gh run list --workflow ci --branch main --event push --commit "{{ commit }}" \
        --json status,conclusion --jq '.[0] | if . == null then "no run" elif .status != "completed" then .status else .conclusion end')"
    [ "$ci" = success ] || { echo "ci-passed: ci has not passed on main for {{ commit }} ($ci)" >&2; exit 1; }

# Say which CI jobs a change needs, from the changed paths on stdin. `tests`:
# the test suite. `mutants`: the full mutation run on main. `full`: the no_std
# build, Kani and the mutants of a pull request's lines. A path that is not
# listed here needs everything. README.md and Markdown under docs/ need the tests
# and the full mutation run: src/lib.rs includes many of them as doctests, which
# also catch mutants.
ci-scope:
    #!/usr/bin/env bash
    set -euo pipefail
    tests=false
    mutants=false
    full=false
    while IFS= read -r path || [ -n "$path" ]; do
        case "$path" in
            README.md | docs/*.md) tests=true mutants=true ;;
            AGENTS.md | CLAUDE.md | CHANGELOG.md | LICENSE | book.toml | bootstrap) ;;
            .editorconfig | .primignore | .git-std.toml | .githooks/*) ;;
            .github/workflows/docs.yml | .github/workflows/release.yml | .github/workflows/fuzz.yml) ;;
            *) tests=true mutants=true full=true ;;
        esac
    done
    printf 'tests=%s\nmutants=%s\nfull=%s\n' "$tests" "$mutants" "$full"

# Check `ci-scope` against a table of paths, and check that every file that
# src/lib.rs includes still runs the tests.
ci-scope-test:
    #!/usr/bin/env bash
    set -euo pipefail
    # The body of `ci-scope`, run directly: starting `just` for each path is slow.
    rules="$(just --show ci-scope | sed -n '/#!/,$p')"
    scope() { printf '%s\n' "$@" | bash -c "$rules" | cut -d= -f2 | tr '\n' ' '; }
    failed=0
    expect() {
        want="$1 $2 $3 "
        shift 3
        got="$(scope "$@")"
        [ "$got" = "$want" ] || { echo "ci-scope-test: $*: got $got, want $want" >&2; failed=1; }
    }
    #      tests mutants full
    for path in src/lib.rs src/fx.rs tests/grid_arith.rs tests/common/big.rs proofs/mod.rs \
        Cargo.toml Cargo.lock rust-toolchain.toml .cargo/mutants.toml justfile \
        .github/workflows/ci.yml .gitignore docs/example.rs checks/fuzz/src/lib.rs unknown/file; do
        expect true true true "$path"
    done
    for path in README.md docs/README.md docs/math/exp.md; do
        expect true true false "$path"
    done
    for path in AGENTS.md CLAUDE.md CHANGELOG.md LICENSE book.toml bootstrap .editorconfig \
        .primignore .git-std.toml .githooks/pre-commit .github/workflows/docs.yml \
        .github/workflows/release.yml .github/workflows/fuzz.yml; do
        expect false false false "$path"
    done
    expect true true true AGENTS.md src/lib.rs CHANGELOG.md
    expect true true false AGENTS.md README.md
    # A later path never clears what an earlier one needs.
    for later in README.md AGENTS.md .editorconfig .githooks/pre-commit .github/workflows/docs.yml; do
        expect true true true src/lib.rs "$later"
    done
    # `ci-changes`: no usable base, no difference, and a base with no file.
    changes() { just ci-changes "$1" | cut -d= -f2 | tr '\n' ' '; }
    empty="$(GIT_AUTHOR_NAME=t GIT_AUTHOR_EMAIL=t@t GIT_COMMITTER_NAME=t GIT_COMMITTER_EMAIL=t@t \
        git commit-tree "$(git mktree </dev/null)" -m empty)"
    for case in ":true true true " "no-such-commit:true true true " \
        "HEAD:false false false " "$empty:true true true "; do
        got="$(changes "${case%%:*}")"
        [ "$got" = "${case#*:}" ] || { echo "ci-scope-test: ci-changes '${case%%:*}': got $got" >&2; failed=1; }
    done
    got="$(printf 'AGENTS.md\nsrc/lib.rs' | bash -c "$rules" | tr '\n' ' ')"
    [ "$got" = "tests=true mutants=true full=true " ] || { echo "ci-scope-test: last line without newline is lost" >&2; failed=1; }
    included="$(sed -nE 's/.*(include_str!\(|#\[path = )"\.\.\/([^"]+)".*/\2/p' src/lib.rs)"
    [ -n "$included" ] || { echo "ci-scope-test: found no include in src/lib.rs" >&2; exit 1; }
    for path in $included; do
        want="true "
        case "$path" in *.md) want="true true " ;; esac
        case "$(scope "$path")" in
            "$want"*) ;;
            *) echo "ci-scope-test: src/lib.rs includes $path, which skips the tests" >&2; failed=1 ;;
        esac
    done
    [ "$failed" = 0 ] || exit 1
    echo "ci-scope-test: ok"

# `ci-scope` for the difference between commit `base` and HEAD. Without a
# commit to compare with, everything runs.
ci-changes base="":
    #!/usr/bin/env bash
    set -euo pipefail
    if git rev-parse --verify --quiet "{{ base }}^{commit}" >/dev/null; then
        git diff --name-only --no-renames "{{ base }}" HEAD | just ci-scope
    else
        printf 'tests=true\nmutants=true\nfull=true\n'
    fi

# Print the last commit of main whose `ci` run passed. CI compares a push with
# it, not with the previous push: a newer push cancels the run before it.
ci-last-passed:
    gh run list --workflow ci --branch main --event push --status success --limit 1 \
        --json headSha --jq '.[0].headSha // ""'

# Push the release commit and its tag.
release-push:
    git push --follow-tags origin main

# Print the commit that set the version now in Cargo.toml.
release-commit:
    #!/usr/bin/env bash
    set -euo pipefail
    version="$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -n 1)"
    [ -n "$version" ] || { echo "release-commit: no version in Cargo.toml" >&2; exit 1; }
    commit="$(git log --first-parent --format=%H -S"version = \"$version\"" -- Cargo.toml | tail -n 1)"
    [ -n "$commit" ] || { echo "release-commit: no commit sets version $version" >&2; exit 1; }
    echo "$commit"

# Tag the commit that set the current version and push the tag: repairs a
# release whose commit reached main without its tag. Like `release`, it
# requires that ci passed on main for that commit.
release-tag-current:
    #!/usr/bin/env bash
    set -euo pipefail
    version="$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -n 1)"
    commit="$(just release-commit)"
    just ci-passed "$commit"
    git fetch origin --tags --quiet
    if git rev-parse -q --verify "refs/tags/v$version" >/dev/null; then
        echo "release-tag-current: v$version already exists" >&2; exit 1
    fi
    git tag -a "v$version" -m "v$version" "$commit"
    git push origin "v$version"
    echo "release-tag-current: tagged $commit as v$version"

# Publish the current version to crates.io, from its tag and not from the
# working tree: main may already hold later commits under the same version.
# Does nothing if the registry has the version. `just publish --dry-run`
# packages and builds without uploading. Needs a crates.io token in
# CARGO_REGISTRY_TOKEN, or `cargo login`; the release workflow gets a
# short-lived one by trusted publishing.
publish *ARGS: toolchain-check
    #!/usr/bin/env bash
    set -euo pipefail
    name="$(sed -n 's/^name = "\(.*\)"$/\1/p' Cargo.toml | head -n 1)"
    version="$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -n 1)"
    # Only this tag: the test below reports one that the remote does not have.
    git fetch origin tag "v$version" --quiet 2>/dev/null || true
    git rev-parse -q --verify "refs/tags/v$version^{commit}" >/dev/null \
        || { echo "publish: no tag v$version: tag the release first" >&2; exit 1; }
    # The sparse index lists one line per published version.
    index="https://index.crates.io/${name:0:2}/${name:2:2}/$name"
    if curl -fsSL "$index" | grep -q "\"vers\":\"$version\""; then
        echo "publish: $name $version is already on crates.io"; exit 0
    fi
    tree="$(mktemp -d)"
    trap 'git worktree remove --force "$tree" 2>/dev/null || true' EXIT
    git worktree add --quiet --detach "$tree" "v$version"
    (cd "$tree" && cargo publish --locked {{ ARGS }})
    echo "publish: $name $version from v$version"

# Set up a fresh clone.
install:
    ./bootstrap

# Remove build artifacts.
clean:
    rm -rf target
