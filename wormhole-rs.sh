#!/bin/sh
# Start the desktop by default, or pass arguments through to the Rust CLI.
set -eu

if [ "$#" -eq 0 ]; then
    set -- --gui
fi

# Locate the checkout without changing how relative document paths resolve.
rust_dir=$(CDPATH= cd -- "$(dirname "$0")/rust" && pwd -P)
target_dir=${CARGO_TARGET_DIR:-"$rust_dir/target"}

for profile in release debug; do
    binary="$target_dir/$profile/wormhole-rs"
    if [ -x "$binary" ]; then
        exec "$binary" "$@"
    fi
done

if ! command -v cargo >/dev/null 2>&1; then
    echo "Wormhole Rust is not built. Install Rust and Cargo, then run this launcher again." >&2
    exit 1
fi

exec cargo run --quiet --locked --release --manifest-path "$rust_dir/Cargo.toml" -- "$@"
