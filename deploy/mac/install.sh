#!/bin/bash
# Per-user macOS (Apple Silicon) installer for infra-agent. No sudo, nothing outside $HOME.
#   ./install.sh check                 dry run: one local sample printed, nothing sent or installed
#   ./install.sh install [--no-load]   copy binary, create device key if absent, write LaunchAgent
#   ./install.sh public-key            print the public key to register as MAC_KEY
#   ./install.sh uninstall [--no-load] stop and remove the LaunchAgent and binary; the key is kept
# --no-load skips launchctl (used by the offline check with a throwaway HOME).
set -euo pipefail
export PATH=/usr/bin:/bin:/usr/sbin:/sbin LC_ALL=C
here=$(cd -- "$(dirname -- "$0")" && pwd)
umask 077
fail(){ echo "$1" >&2; exit 1; }
[[ $(uname -sm) == 'Darwin arm64' ]] || fail 'Requires macOS on Apple Silicon (arm64)'
[[ $EUID != 0 ]] || fail 'Run as your ordinary user, not root'
[[ -n "${HOME:-}" && -d "$HOME" && "$HOME" == /* ]] || fail 'HOME must be an absolute directory'
label=dev.hypercoding.infra-agent
root="$HOME/Library/Application Support/infra-agent"
plist="$HOME/Library/LaunchAgents/$label.plist"
log="$HOME/Library/Logs/infra-agent.log"
bin="${INFRA_AGENT_BIN:-$here/infra-agent}"
load=1
[[ "${2:-}" == --no-load ]] && load=0
[[ $# -le 2 && ( -z "${2:-}" || "${2:-}" == --no-load ) ]] || fail 'Unknown option'
domain="gui/$(id -u)"
check_sample(){
  # The agent itself rejects anything outside the schema; also require schema 2 and node mac.
  local out
  out=$("$1" sample mac) || fail 'No local sample. See the runbook.'
  [[ ${#out} -le 1024 && $out == *'"node":"mac"'* && $out == *'"schema":2'* ]] || fail 'Unexpected sample'
  printf '%s\n' "$out"
}
case "${1:-}" in
  check)
    [[ -x "$bin" ]] || fail "Missing executable $bin"
    check_sample "$bin"
    echo 'Dry run only: nothing was sent, installed or scheduled.' >&2
    ;;
  public-key)
    [[ -f "$root/device.key" ]] || fail 'No device key. Run install first.'
    "$root/infra-agent" public-key <"$root/device.key"
    ;;
  install)
    [[ -x "$bin" ]] || fail "Missing executable $bin"
    file "$bin" | grep -q 'Mach-O 64-bit executable arm64' || fail 'Binary is not a macOS arm64 executable'
    check_sample "$bin" >/dev/null
    [[ ! -e "$plist" ]] || fail "Existing $plist. Run uninstall first."
    mkdir -p "$root" "$HOME/Library/LaunchAgents" "$HOME/Library/Logs"
    chmod 700 "$root"
    install -m 0755 "$bin" "$root/infra-agent"
    if [[ ! -f "$root/device.key" ]]; then
      openssl rand -hex 32 >"$root/device.key.tmp"
      chmod 600 "$root/device.key.tmp"
      mv "$root/device.key.tmp" "$root/device.key"
    fi
    [[ $(stat -f %Lp "$root/device.key") == 600 ]] || fail 'device.key must be mode 600'
    esc(){ printf '%s' "$1" | sed -e 's/[&|\\]/\\&/g'; }
    sed -e "s|@ROOT@|$(esc "$root")|g" -e "s|@LOG@|$(esc "$log")|g" "$here/$label.plist" >"$plist.tmp"
    chmod 644 "$plist.tmp"
    plutil -lint "$plist.tmp" >/dev/null || { rm -f "$plist.tmp"; fail 'Invalid plist'; }
    mv "$plist.tmp" "$plist"
    if (( load )); then launchctl bootstrap "$domain" "$plist"; fi
    echo 'Installed. Register this public key as MAC_KEY on infra-telemetry:' >&2
    "$root/infra-agent" public-key <"$root/device.key"
    ;;
  uninstall)
    if (( load )); then launchctl bootout "$domain/$label" 2>/dev/null || true; fi
    rm -f "$plist" "$root/infra-agent"
    echo "Removed the LaunchAgent and binary. Device key kept at $root/device.key (delete it only after revoking MAC_KEY)." >&2
    ;;
  *) fail 'Usage: ./install.sh check | install [--no-load] | public-key | uninstall [--no-load]' ;;
esac
