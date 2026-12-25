#!/usr/bin/env bash
#
# The gate for the Rust crate; the repo's ci.sh runs it too. It builds target/release/bruce,
# which the parity test and RustEnabled run.
#
# Usage: ./ci.sh [cargo test args]
set -euo pipefail

cd "$(dirname "${BASH_SOURCE[0]}")"

step() { printf '\n=== %s ===\n' "$1"; shift; "$@"; }

# -P keeps the snapshot folder off sys.path: run from inside it, its
# `types/` package would shadow the standard library's.
step "sema snapshot staging check" uv run python -P \
  src/sema/check_staging.py src/sema_seed_request.yaml \
  --deploy-branch main
step "rustfmt" cargo fmt --check
step "clippy" cargo clippy --release --locked --all-targets -- -D warnings
step "cargo build" cargo build --release --locked
step "cargo test" cargo test --release --locked "$@"

printf '\nAll checks passed.\n'
