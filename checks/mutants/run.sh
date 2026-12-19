#!/usr/bin/env bash
# Mutation testing in two passes, for the `mutants` recipes. The arguments
# select the mutants and go to the first pass of cargo-mutants as they are:
# `--shard`, `--sharding`, `--in-diff`, `--file` and `--re`, each with its
# value, and nothing else. An option that changes how a mutant is built or
# where the results go would not reach the second pass.
#
# `cargo test` runs the test files in the order of their names, so the
# exhaustive and the grid tests, minutes of them, run before the oracle
# tests, seconds of them. A mutant that the unit tests miss then waits for
# the slow files even when an oracle test catches it.
#
# The first pass builds and runs the unit tests and the oracle tests only.
# The second pass runs the whole suite, on the mutants that the first one
# missed and on no other. A mutant counts as caught when either pass catches
# it, so the result is that of one pass with the whole suite.
set -euo pipefail

args=("$@")
for ((i = 0; i < ${#args[@]}; i += 2)); do
    case "${args[$i]}" in
        --shard | --sharding | --in-diff | --file | --re)
            [ $((i + 1)) -lt ${#args[@]} ] || { echo "mutants: ${args[$i]} needs a value" >&2; exit 1; }
            ;;
        *)
            echo "mutants: ${args[$i]} is not an option that selects mutants" >&2
            exit 1
            ;;
    esac
done

# The fast tests, given to cargo itself: the build of a mutant then compiles
# these test files and not the others.
fast=(--cargo-arg=--lib)
for file in tests/oracle_*.rs; do
    fast+=("--cargo-arg=--test=$(basename "$file" .rs)")
done
# For the test of this script: a first pass that catches nothing.
if [ -n "${MUTANTS_FAST_TESTS:-}" ]; then
    read -r -a fast <<<"$MUTANTS_FAST_TESTS"
fi

status=0
cargo mutants --no-shuffle --jobs 4 "$@" "${fast[@]}" || status=$?
# 0: every mutant caught. 2: some missed. 3: some timed out. Anything else
# is a failure of the run itself (a baseline that does not pass, a bad
# option).
case "$status" in
    0) exit 0 ;;
    2 | 3) ;;
    *) exit "$status" ;;
esac

# The names of the mutants to try again, each as a regular expression that
# matches it and nothing else. The selection of the first pass is dropped:
# a name holds its file, line and column.
again=()
while IFS= read -r name; do
    [ -n "$name" ] || continue
    # shellcheck disable=SC2016  # a sed expression, not a shell one
    again+=(--re "^$(printf '%s' "$name" | sed 's/[][\\.*^$()+?{}|]/\\&/g')\$")
done < <(cat mutants.out/missed.txt mutants.out/timeout.txt)
count=$((${#again[@]} / 2))
[ "$count" -gt 0 ] || { echo "mutants: the first pass failed and named no mutant" >&2; exit 1; }
echo "mutants: $count mutants passed the unit and oracle tests; the whole suite now runs on them."
status=0
cargo mutants --no-shuffle --jobs 4 "${again[@]}" || status=$?
# Every name must have selected its mutant: a mutant that the second pass
# did not test is not caught.
tested="$(cat mutants.out/caught.txt mutants.out/missed.txt mutants.out/timeout.txt \
    mutants.out/unviable.txt | wc -l)"
if [ "$tested" -ne "$count" ]; then
    echo "mutants: the second pass tested $tested mutants of the $count that the first one missed" >&2
    exit 1
fi
exit "$status"
