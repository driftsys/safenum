#!/usr/bin/env bash
# Builds checks/no-fmt for a bare-metal target and fails if the program
# contains a symbol of core::fmt: the text written into a byte buffer and the
# logging through defmt must not need the formatting machinery. Usage: check.sh [target]
set -euo pipefail

target="${1:-thumbv7em-none-eabi}"
cd "$(dirname "$0")"
rustup target add "$target" >&2

# The symbols of core::fmt in the program built with the given options, one
# per line. Both manglings spell the path with its lengths: 4core3fmt.
fmt_symbols() {
    cargo build --release --locked --target "$target" "$@" >&2
    grep -a -o '[A-Za-z0-9_$.]*4core3fmt[A-Za-z0-9_$.]*' \
        "target/$target/release/no-fmt" | sort -u || true
}

for level in 3 s; do
    found="$(CARGO_PROFILE_RELEASE_OPT_LEVEL="$level" fmt_symbols)"
    if [ -n "$found" ]; then
        echo "no-fmt: checked_text or a defmt implementation links core::fmt at opt-level $level:" >&2
        echo "$found" >&2
        exit 1
    fi
done

# The same search on a program that does call Display must find something.
if [ -z "$(fmt_symbols --features canary)" ]; then
    echo "no-fmt: no symbol of core::fmt in a program that uses Display: the check cannot fail" >&2
    exit 1
fi
echo "no-fmt: checked_text and the defmt implementations do not link core::fmt."
