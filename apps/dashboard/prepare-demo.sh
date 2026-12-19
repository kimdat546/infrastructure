#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/../.."
mkdir -p apps/dashboard/src/lib/generated
cargo run --locked --offline -q -p infra-finops-json --bin infra -- demo > apps/dashboard/src/lib/generated/demo.json
