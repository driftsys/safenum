# justfile — the one definition of every gate. CI (.github/workflows/ci.yml)
# runs these recipes and holds no copy of any gate command.

set shell := ["bash", "-euo", "pipefail", "-c"]
# On Windows "bash" can resolve to the WSL stub; Git Bash ships sh.exe.
set windows-shell := ["sh", "-eu", "-c"]

# The bare-metal target used to prove the crate builds without std.
no_std_target := "thumbv7em-none-eabi"

# List recipes.
[private]
default:
    @just --list

# Reformat the connective tissue (prim) and Rust (cargo fmt) in place.
fmt:
    prim .
    cargo fmt --all

# Connective-tissue gate, no writes: prim formatting + floor lint.
check:
    prim fmt --check .
    prim lint .

# Rust formatting gate, no writes.
fmt-check:
    cargo fmt --all --check

# Clippy with warnings denied.
lint:
    cargo clippy --all-targets --locked -- -D warnings

# Compile; --locked refuses to rewrite a stale Cargo.lock.
compile:
    cargo build --locked

# Run the test suite (proptest oracle, exhaustive small-range checks, doctests).
test:
    cargo test --all --locked

# Build for a bare-metal target: fails if anything pulls in std.
no-std:
    rustup target add {{ no_std_target }}
    cargo build --locked --target {{ no_std_target }}

# Run the Kani proof harnesses in proofs/ (needs cargo-kani).
kani:
    cargo kani

# Mutation testing: every mutant of src/ must be caught by the tests
# (needs cargo-mutants).
mutants:
    cargo mutants --no-shuffle --jobs 4

# One part of the full run: part `k` (from 0) of `n`. CI runs the parts side
# by side on main; together they are `just mutants`.
mutants-shard k n:
    cargo mutants --no-shuffle --jobs 4 --shard {{k}}/{{n}}

# Mutation testing limited to the lines changed since `base`: the quick
# check for a pull request. The full run stays the reference on main.
# CI cuts it into parts `k` of `n`, as the full run.
mutants-diff base="main" k="0" n="1":
    mkdir -p target
    git diff "origin/{{base}}...HEAD" > target/mutants.diff
    cargo mutants --no-shuffle --jobs 4 --in-diff target/mutants.diff --shard {{k}}/{{n}}

# Build the book into target/book (needs mdbook).
book:
    mdbook build

# Serve the book locally and rebuild on change.
book-serve:
    mdbook serve

# Lint the shell scripts.
shellcheck:
    shellcheck -x bootstrap .githooks/pre-push-gate.sh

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
build: toolchain-check check fmt-check compile test lint no-std shellcheck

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
# the test suite. `full`: also the no_std build, Kani and mutation testing.
# A path that is not listed here needs everything. README.md and docs/ need the
# tests because src/lib.rs includes them as doctests.
ci-scope:
    #!/usr/bin/env bash
    set -euo pipefail
    tests=false
    full=false
    while IFS= read -r path; do
        case "$path" in
            README.md | docs/*.md) tests=true ;;
            AGENTS.md | CLAUDE.md | CHANGELOG.md | LICENSE | book.toml | bootstrap) ;;
            .editorconfig | .gitignore | .primignore | .git-std.toml | .githooks/*) ;;
            .github/workflows/docs.yml | .github/workflows/release.yml) ;;
            *) tests=true full=true ;;
        esac
    done
    printf 'tests=%s\nfull=%s\n' "$tests" "$full"

# `ci-scope` for the difference between commit `base` and HEAD. Without a
# commit to compare with, everything runs.
ci-changes base="":
    #!/usr/bin/env bash
    set -euo pipefail
    if git rev-parse --verify --quiet "{{ base }}^{commit}" >/dev/null; then
        git diff --name-only --no-renames "{{ base }}" HEAD | just ci-scope
    else
        printf 'tests=true\nfull=true\n'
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

# Set up a fresh clone.
install:
    ./bootstrap

# Remove build artifacts.
clean:
    rm -rf target
