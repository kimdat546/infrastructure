#!/bin/bash
set -euo pipefail
export PATH=/usr/sbin:/usr/bin:/sbin:/bin LC_ALL=C
cd -- "$(dirname -- "$0")"
umask 077
fail(){ echo "$1" >&2; exit 1; }
[[ $(uname -sm) == 'Linux x86_64' ]] || fail "Requires Linux x86_64"
sha256sum --strict --check SHA256SUMS
case "${1:-}" in
  check)
    [[ $EUID != 0 ]] || fail "Run check as your ordinary account"
    exec ./infra-updater probe "$PWD/infra-agent"
    ;;
  install) ;;
  *) fail 'Usage: ./install.sh check | sudo ./install.sh install RELEASE_PUBLIC_HEX' ;;
esac
[[ $EUID == 0 && $# == 2 && $2 =~ ^[a-f0-9]{64}$ && $2 != 0000000000000000000000000000000000000000000000000000000000000000 ]] || fail "Requires root and a release public key"
[[ $(hostname -s) == thinkpad-e480 && -d /run/systemd/system && -e /etc/debian_version ]] || fail "Wrong pilot host"
for utility in flock timeout curl systemctl systemd-analyze openssl; do
  [[ -x /usr/bin/$utility ]] || fail "Missing $utility"
done
if getent passwd infra-pilot >/dev/null || getent group infra-pilot >/dev/null; then fail 'Account conflict'; fi
for path in /opt/infra-pilot /etc/infra-pilot /var/lib/{,private/}infra-pilot /{etc,run,usr/lib}/systemd/system/infra-pilot.{service,timer}{,.d}; do
  [[ ! -e "$path" && ! -L "$path" ]] || fail "Existing path $path. Refusing to overwrite."
done
install -d -m 0755 /opt/infra-pilot /etc/infra-pilot
install -m 0755 infra-agent infra-updater /opt/infra-pilot/
printf '%s\n' "$2" >/etc/infra-pilot/release.pub
chmod 644 /etc/infra-pilot/release.pub
openssl rand -hex 32 >/etc/infra-pilot/device.key
install -m 0644 infra-pilot.service infra-pilot.timer /etc/systemd/system/
systemd-analyze verify /etc/systemd/system/infra-pilot.{service,timer}
systemctl daemon-reload
echo 'Staged only. Timer disabled. Public enrollment key:'
/opt/infra-pilot/infra-agent public-key </etc/infra-pilot/device.key
