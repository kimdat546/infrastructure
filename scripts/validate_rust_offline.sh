#!/usr/bin/env bash
# No credentials, installations, network requests, deployment or Docker operations.
set -euo pipefail
cd "$(dirname "$0")/.."
# Independent Docker TSV is frozen; cargo test compares the typed estimator against it.
command -v cargo >/dev/null || { printf '%s\n' 'RUST_CHECK=NOT_RUN_CARGO_MISSING'; exit 1; }
command -v rustc >/dev/null
export CARGO_NET_OFFLINE=true
# The maintained repository must remain free of legacy handwritten JS/Python.
legacy=$(git ls-files -- '*.js' '*.mjs' '*.cjs' '*.py')
if [ -n "$legacy" ]; then
  printf '%s\n' 'LEGACY_SOURCE_PRESENT'
  exit 1
fi
rustc --version
cargo --version
cargo check --workspace --locked --offline
cargo test --workspace --locked --offline
cargo run --locked --offline -q -p infra-finops-json --bin infra -- inventory validate
# Formatting/lint/wasm are independent validation gates, not silent successes.
status=0
cargo fmt --all --check || status=1
cargo clippy --workspace --all-targets --locked --offline -- -D warnings || status=1
if command -v rustup >/dev/null && rustup target list --installed | grep -Fxq wasm32-unknown-unknown; then
  cargo check -p infra-core -p infra-finops-json --target wasm32-unknown-unknown --locked --offline || status=1
else
  printf '%s\n' 'WASM_CHECK=NOT_RUN_TARGET_NOT_INSTALLED'
  status=1
fi
exit "$status"
