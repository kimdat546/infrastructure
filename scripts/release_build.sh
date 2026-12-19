#!/usr/bin/env bash
# Reproducible release build for one Worker target (M5, runbooks/RELEASE.md).
# Offline and locked: uses the existing Cargo.lock and apps/dashboard/package-lock.json
# install (npm ci) only. Prints nothing secret; reads no credentials.
set -euo pipefail
cd "$(dirname "$0")/.."
export PATH="$PWD/apps/dashboard/node_modules/.bin:$PATH"
export SOURCE_DATE_EPOCH="$(git log -1 --format=%ct HEAD)"
# Pins SvelteKit version.name (default Date.now()) so assets.js is reproducible.
export INFRA_BUILD_VERSION="$(git rev-parse --short=12 HEAD)"
case "${1:-}" in
  dashboard)
    cargo build --offline --locked --release -p infra-edge --lib --target wasm32-unknown-unknown
    bash apps/dashboard/prepare-demo.sh
    (cd apps/dashboard && VITE_INFRA_PRIVATE=1 npm run build)
    node apps/edge/bundle.ts
    node apps/edge/build.ts
    ;;
  telemetry)
    node apps/edge/bundle.ts
    ;;
  *)
    echo "usage: scripts/release_build.sh dashboard|telemetry" >&2
    exit 2
    ;;
esac
