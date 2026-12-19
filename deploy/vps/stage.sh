#!/usr/bin/env bash
# Render a first-install script locally. Pipe only to a verified host's bash -s.
set -euo pipefail
die() { echo "$*" >&2; exit 1; }
[[ $# == 2 ]] || die "usage: stage.sh /path/to/infra-agent expected-sha256"
agent=$1
expected=$2
here=$(cd "$(dirname "$0")" && pwd)
[[ -f $agent && ! -L $agent && $expected =~ ^[a-f0-9]{64}$ ]] || die "invalid input"
actual=$(shasum -a 256 < "$agent")
[[ ${actual%% *} == "$expected" ]] || die "agent digest mismatch"
service=$here/infra-vps.service
timer=$here/infra-vps.timer
[[ -s $service && -s $timer ]] || die "missing units"

printf '#!/bin/bash\nexpected=%s\n' "$expected"
cat <<'REMOTE'
set -euo pipefail
set -C
umask 077
ulimit -c 0
export PATH=/usr/sbin:/usr/bin:/sbin:/bin
[[ $EUID == 0 && $(uname -sm) == 'Linux x86_64' ]]
[[ -d /run/systemd/system && -x /usr/bin/curl && -x /bin/df ]]
for controller in cpu memory pids; do
    grep -qw "$controller" /sys/fs/cgroup/cgroup.controllers
done
for tool in base64 sha256sum openssl systemd-analyze getent; do
    command -v "$tool" >/dev/null
done
bin=/usr/local/lib/infra-vps
keys=/etc/infra-vps
unit=/etc/systemd/system/infra-vps
for path in "$bin" "$keys" "$unit.service" "$unit.timer"; do
    [[ ! -e $path && ! -L $path ]] || { echo "existing installation path" >&2; exit 1; }
done
for db in passwd group; do
    if getent "$db" infra-vps >/dev/null; then exit 1; fi
done
for name in infra-vps.service infra-vps.timer; do
    [[ $(systemctl show "$name" -p LoadState --value) == not-found ]]
done
mkdir -m 0755 "$bin"
base64 -d > "$bin/infra-agent" <<'BINARY'
REMOTE
base64 < "$agent" | fold -w 76
printf '\nBINARY\n'
cat <<'REMOTE'
printf '%s  %s\n' "$expected" "$bin/infra-agent" | sha256sum --check --status
chmod 0755 "$bin/infra-agent"
cat > "$unit.service" <<'SERVICE'
REMOTE
cat "$service"
printf 'SERVICE\n'
cat <<'REMOTE'
cat > "$unit.timer" <<'TIMER'
REMOTE
cat "$timer"
printf 'TIMER\n'
cat <<'REMOTE'
chmod 0644 "$unit.service" "$unit.timer"
systemd-analyze verify "$unit.service" "$unit.timer"
mkdir -m 0700 "$keys"
openssl rand -hex 32 > "$keys/device.key"
chmod 0400 "$keys/device.key"
"$bin/infra-agent" public-key < "$keys/device.key" >/dev/null
echo "Verified and staged. Timer remains disabled."
REMOTE
