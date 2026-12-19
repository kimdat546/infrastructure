#!/usr/bin/env bash
# Exercise offline packaging, a disposable release key, probe and rejection. No service changes.
set -euo pipefail
cd "$(dirname "$0")/.."
umask 077
root=$(mktemp -d)
trap 'rm -rf -- "$root"' EXIT
mkdir "$root/pilot"
cp deploy/thinkpad/* target/x86_64-unknown-linux-gnu/release/infra-{agent,updater} "$root/pilot/"
cd "$root/pilot"
sha256sum infra-* release.ts install.sh HUONG-DAN.md > SHA256SUMS
./install.sh check >/dev/null
systemd-analyze verify "$PWD"/infra-pilot.{service,timer}
pub=$(node release.ts init "$root/test.key")
[[ "$pub" == "$(node release.ts public "$root/test.key")" ]]
manifest=$(node release.ts sign "$root/test.key" 2 infra-agent)
./infra-updater verify "$pub" "$manifest" infra-agent
if ./infra-updater verify "$pub" "$manifest" infra-updater 2>/dev/null; then exit 1; fi
if ./infra-updater verify "$pub" "${manifest/ 2 / 3 }" infra-agent 2>/dev/null; then exit 1; fi
printf x >>infra-agent
if ./install.sh check >/dev/null 2>&1; then exit 1; fi
echo 'Pilot package, signature, digest, negative tests and unit syntax passed'
