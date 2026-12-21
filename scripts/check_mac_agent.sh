#!/usr/bin/env bash
# Offline macOS arm64 check: build, dry-run sample on this Mac, then install/uninstall into a throwaway
# HOME under .local/ without launchctl. Nothing is sent, scheduled or written to the real home.
set -euo pipefail
cd "$(dirname "$0")/.."
[[ $(uname -sm) == 'Darwin arm64' ]] || { echo 'NOT RUN: requires macOS arm64'; exit 0; }
mkdir -p "$PWD/.local"
export CARGO_TARGET_DIR="$PWD/.local/mac-agent-target"
cargo build --release --locked --offline --target aarch64-apple-darwin -p infra-native --bin infra-agent
bin="$CARGO_TARGET_DIR/aarch64-apple-darwin/release/infra-agent"
file "$bin" | grep -q 'Mach-O 64-bit executable arm64'
plutil -lint deploy/mac/dev.hypercoding.infra-agent.plist >/dev/null
INFRA_AGENT_BIN="$bin" deploy/mac/install.sh check
home=$(mktemp -d "$PWD/.local/mac-home.XXXXXXXX")
trap 'rm -rf -- "$home"' EXIT
run(){ HOME="$home" INFRA_AGENT_BIN="$bin" deploy/mac/install.sh "$@"; }
pub=$(run install --no-load 2>/dev/null)
[[ $pub =~ ^[0-9a-f]{64}$ ]]
[[ $(run public-key) == "$pub" ]]
root="$home/Library/Application Support/infra-agent"
plist="$home/Library/LaunchAgents/dev.hypercoding.infra-agent.plist"
[[ $(stat -f %Lp "$root/device.key") == 600 && $(stat -f %Lp "$root") == 700 ]]
plutil -lint "$plist" >/dev/null
[[ $(plutil -extract StandardInPath raw "$plist") == "$root/device.key" ]]
[[ $(plutil -extract ProgramArguments.0 raw "$plist") == "$root/infra-agent" ]]
HOME="$home" node scripts/check_mac_calendar.ts --rendered < "$plist"
[[ $(plutil -extract EnvironmentVariables.INFRA_TELEMETRY_URL raw "$plist") == https://telemetry.hypercoding.dev/v1/samples ]]
! grep -q '@ROOT@\|@LOG@' "$plist"
# A second install refuses to overwrite; signed-sample works with the generated key and sends nothing.
if run install --no-load 2>/dev/null; then exit 1; fi
"$root/infra-agent" signed-sample mac <"$root/device.key" | grep -q '"signature":"[0-9a-f]\{128\}"'
run uninstall --no-load 2>/dev/null
[[ ! -e "$plist" && ! -e "$root/infra-agent" && -f "$root/device.key" ]]
# Reinstall keeps the existing identity.
[[ $(run install --no-load 2>/dev/null) == "$pub" ]]
echo 'PASS: macOS arm64 agent build, real dry-run sample, LaunchAgent install/uninstall in a throwaway HOME (launchctl not invoked)'
