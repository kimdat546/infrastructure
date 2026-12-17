#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/../.."
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
tsc --strict --target ES2022 --module commonjs --outDir "$work" apps/dashboard/src/overview.ts
OVERVIEW_MODULE="$work/overview.js" OVERVIEW_REPORT="$PWD/reports/finops/2026-12-18-infrastructure-baseline.json" node --test apps/dashboard/overview.test.cjs
if [[ $# -gt 0 ]]; then
  node -e 'const fs=require("node:fs"); const m=require(process.argv[1]); process.stdout.write(m.renderOverview(m.projectSnapshot(JSON.parse(fs.readFileSync(process.argv[2],"utf8")))));' "$work/overview.js" reports/finops/2026-12-18-infrastructure-baseline.json > "$1"
fi
