#!/usr/bin/env bash
# Offline after provisioning the same frontend/browser toolchain as the native tests.
set -euo pipefail
cd "$(dirname "$0")/.."
export PATH="$PWD/apps/dashboard/node_modules/.bin:$PATH"
node apps/edge/miniflare-qa.ts
cargo build --offline --locked -p infra-api --bin infra-api
cargo build --offline --locked -p infra-finops-json --bin infra
cargo build --offline --locked --release -p infra-edge --lib --target wasm32-unknown-unknown
cargo clippy --offline --locked -p infra-edge --lib --target wasm32-unknown-unknown -- -D warnings
# infra-mcp-dev multi-client adapter: Rust Wasm core + TypeScript Web Crypto entry (not deployed).
cargo build --offline --locked --release -p infra-mcp-edge --lib --target wasm32-unknown-unknown
cargo clippy --offline --locked -p infra-mcp-edge --lib --target wasm32-unknown-unknown -- -D warnings
bash apps/dashboard/prepare-demo.sh
(
  cd apps/dashboard
  export VITE_INFRA_PRIVATE=1
  npm run check
  npm run build
  playwright test --config playwright.private.config.ts
  node acceptance/private-origin.ts
)
tsc --ignoreConfig --strict --module esnext --target es2022 --moduleResolution bundler \
  --lib ES2022,DOM --noEmit apps/edge/modules.d.ts apps/edge/worker.ts \
  apps/edge/finops-browser-worker.ts apps/telemetry/receiver.ts apps/telemetry/retention.ts
node apps/edge/bundle.ts
tsc --ignoreConfig --strict --module esnext --target es2022 --moduleResolution bundler \
  --lib ES2022,DOM --noEmit apps/edge/modules.d.ts apps/mcp/entry.ts
node apps/mcp/bundle.ts
node apps/mcp/test.ts
node apps/edge/build.ts
cargo build --locked --offline -p infra-native --bin infra-agent
node apps/telemetry/test.ts
node apps/telemetry/retention-qa.ts
node apps/telemetry/migrate-qa.ts
node --test apps/telemetry/qa-samples.test.ts
node apps/edge/test.ts
node apps/edge/finops-browser.ts
cargo build --locked --offline -p infra-edge --bin prepare-observation
tsc --ignoreConfig --strict --target es2022 --module esnext --moduleResolution bundler \
  --outDir target/sync apps/edge/sync/refresh.ts apps/edge/sync/operator.ts
node --test apps/edge/sync/refresh.test.ts apps/edge/sync/operator.test.ts
node --test apps/edge/worker-access.test.ts apps/edge/worker-finops.test.ts
