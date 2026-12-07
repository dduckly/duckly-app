#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."

echo "==> fmt"
cargo fmt --check

echo "==> clippy"
cargo clippy --all-targets -- -D warnings

echo "==> test"
cargo test

echo "==> doc"
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps
