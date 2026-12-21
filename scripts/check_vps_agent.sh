#!/usr/bin/env bash
# Offline checks. Never run the rendered installer or contact a host.
set -euo pipefail
cd "$(dirname "$0")/.."
stage=deploy/vps/stage.sh
service=deploy/vps/infra-vps.service
timer=deploy/vps/infra-vps.timer
unit_lines() {
    local path=$1
    shift
    local line
    for line; do
        grep -Fxq "$line" "$path" || { echo "missing $line" >&2; exit 1; }
    done
}
unit_lines "$service" Type=oneshot DynamicUser=yes User=infra-vps \
    StandardInput=file:/etc/infra-vps/device.key StandardOutput=null \
    'ExecStart=/usr/local/lib/infra-vps/infra-agent push vps' \
    'Environment=INFRA_TELEMETRY_URL=https://telemetry.hypercoding.dev/v1/samples' \
    TimeoutStartSec=20s CPUQuota=10% MemoryMax=32M MemorySwapMax=0 \
    Nice=15 IOSchedulingClass=idle NoNewPrivileges=yes CapabilityBoundingSet= ProtectSystem=strict
unit_lines "$timer" 'OnCalendar=*-*-* *:00/5:00 UTC' AccuracySec=1s Persistent=no \
    DeferReactivation=yes RandomizedDelaySec=0 Unit=infra-vps.service WantedBy=timers.target
[[ $(grep -c '^Exec' "$service") == 1 ]]
if grep -Eiq 'updater|manifest|thinkpad|RemainAfterExit|On(Active|Boot|Startup|UnitActive|UnitInactive)Sec|Restart=' "$timer" "$service"; then
    echo "unexpected trigger or update path" >&2
    exit 1
fi

# Exercise wrapping with a multi-line fixture, compare decoded bytes and both units.
fixture=$stage
digest=$(shasum -a 256 < "$fixture")
digest=${digest%% *}
for invalid in bad "$(printf '%064d' 0)"; do
    if output=$("$stage" "$fixture" "$invalid" 2>/dev/null) || [[ -n $output ]]; then
        echo "bad digest must fail before emitting any commands" >&2
        exit 1
    fi
done
rendered=$("$stage" "$fixture" "$digest")
bash -n <<< "$rendered"
grep -Fxq "expected=$digest" <<< "$rendered"
extract() {
    awk -v tag="$1" -v q="'" '
        $0 == tag {exit}
        body {print}
        index($0, "<<" q tag q) {body=1}
    ' <<< "$rendered"
}
extract BINARY | base64 -d | cmp "$fixture" -
extract SERVICE | cmp "$service" -
extract TIMER | cmp "$timer" -
echo "VPS staging checks passed"
