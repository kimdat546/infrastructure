#!/usr/bin/env bash
set -euo pipefail
root=$PWD
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
python3 - "$dir" <<'PY'
import sys,yaml,pathlib,subprocess
d=pathlib.Path(sys.argv[1])
jobs=yaml.safe_load(open('.github/workflows/agent-release.yml'))['jobs']
for job in jobs.values():
 for step in job['steps']:
  if 'run' in step:subprocess.run(['bash','-n'],input=step['run'],text=True,check=True)
(d/'sign').write_text(jobs['release']['steps'][2]['run'])
PY
cd "$dir"
export ASSET=infra-agent-linux-x86_64 BUILD=1
bin="$root/target/x86_64-unknown-linux-gnu/release"
cp "$bin/infra-agent" "$ASSET"
export SIGNING_KEY PUBLIC_HEX
SIGNING_KEY=$(openssl genpkey -algorithm ED25519)
PUBLIC_HEX=$(openssl pkey -pubout -outform DER <<<"$SIGNING_KEY" | tail -c 32 | od -An -tx1 -v | tr -d ' \n')
if PUBLIC_HEX=wrong bash -eo pipefail sign; then exit 1; fi
bash -eo pipefail sign
"$bin/infra-updater" verify "$PUBLIC_HEX" "$(cat manifest.txt)" "$ASSET"
printf x >> "$ASSET"
if "$bin/infra-updater" verify "$PUBLIC_HEX" "$(cat manifest.txt)" "$ASSET" 2>/dev/null; then exit 1; fi
echo 'Tampering rejected'
