#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/../.."
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cargo run --locked --offline -q -p infra-finops-json --bin infra -- demo > "$work/demo.json"
if cargo run --locked --offline -q -p infra-finops-json --bin infra -- live > "$work/rejected.json" 2>/dev/null; then
  echo "Unexpected live CLI command accepted"; exit 1
fi
test ! -s "$work/rejected.json"
tsc --strict --target ES2022 --module commonjs --outDir "$work" apps/dashboard/src/dashboard-contract.ts apps/dashboard/src/gallery.ts
CONTRACT_MODULE="$work/dashboard-contract.js" GALLERY_MODULE="$work/gallery.js" DEMO_JSON="$work/demo.json" node --test apps/dashboard/gallery.test.cjs
if [[ $# -gt 0 ]]; then
  node -e 'const fs=require("node:fs");const g=require(process.argv[1]);process.stdout.write(g.renderGallery(JSON.parse(fs.readFileSync(process.argv[2],"utf8"))))' "$work/gallery.js" "$work/demo.json" > "$1"
fi
