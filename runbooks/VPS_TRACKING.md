# VPS telemetry

One authorized Linux host uses the existing `vps` identity. The owner confirmed
that the older SSH entry refers to the same host. Keep a single sender. The
[agent](../crates/infra-native/src/bin/infra-agent.rs) signs schema 2 samples
with Ed25519 and accepts only HTTP 204 from
`https://telemetry.hypercoding.dev/v1/samples`. There is no update channel,
listener, remote command input or Cloudflare schedule.

## Pause and resume

On the enrolled host, using the existing administrative session, run

```sh
systemctl disable --now infra-vps.timer
systemctl stop infra-vps.service
systemctl is-active infra-vps.timer infra-vps.service
```

Both units should be inactive (check each unit's state, not just the command's
exit status). This administrative pause is not a timer migration or rollback.
Keep the key, binding and D1 data. Elapsed time since the last sample alone
does not make resume safe. Check retained **service and timer** timestamps
and the [rearm gate](THINKPAD_PILOT.md#calendar-cutover-and-rollback-gate-thinkpad-and-vps)
before any separately approved resume; if a safe rearm is unproven, stay
paused. Do not rerun staging or change enablement to clear history.

## First installation only

1. Verify the approved host key with strict batch SSH. Confirm synchronized time,
   x86-64 Linux, systemd with cgroup v2 CPU, memory and pids controllers, and
   root-owned installation parents. Check existing agent paths, keys, units,
   users and overrides. Record available RAM, swap activity, memory pressure,
   service health, container health and restarts privately. Stop on conflicts or
   resource pressure. Never compile on the VPS.
2. Check the custom domain, TLS, sole active and latest version of
   `infra-telemetry`, [receiver digest](MACHINE_TELEMETRY.md#current-deployment),
   runtime and binding metadata. Require `MACHINES` to point to `infra-machines`.
   Confirm there is no `VPS_KEY` or existing sender for this node. The [D1
   estimates](MACHINE_TELEMETRY.md#retention-and-history) assume 288 samples/day.
3. Verify the reviewed main commit and clean build inputs. Build locally with
   the locked dependencies. The following uses Apple Silicon with the musl
   Rust target, clang and llvm-tools already available.

```bash
set -euo pipefail
umask 077
mkdir -p .local
export TMPDIR="$PWD/.local" CARGO_TARGET_DIR="$PWD/.local/target"
cargo test --locked --offline -p infra-native --bin infra-agent
bash scripts/check_vps_agent.sh
B=$(rustc --print sysroot)/lib/rustlib/aarch64-apple-darwin/bin
CC_x86_64_unknown_linux_musl=clang \
CFLAGS_x86_64_unknown_linux_musl='--target=x86_64-unknown-linux-gnu -ffreestanding -nostdlibinc -DRING_CORE_NOSTDLIBINC' \
AR_x86_64_unknown_linux_musl=$B/llvm-ar \
RUSTFLAGS='-C target-feature=+crt-static -C linker=rust-lld -C linker-flavor=ld.lld' \
cargo build --release --offline --locked --target x86_64-unknown-linux-musl -p infra-native --bin infra-agent
agent=$CARGO_TARGET_DIR/x86_64-unknown-linux-musl/release/infra-agent
file "$agent"
"$B/llvm-readobj" --needed-libs "$agent"
shasum -a 256 "$agent"
```

4. Require x86-64 static ELF with no needed libraries. Record its SHA-256 with
   the source revision. Review the [stager](../deploy/vps/stage.sh) and both
   units. Render using the independently recorded digest, then syntax-check
   before sending. With an already authorized root session and the verified
   host selected locally, use

```bash
deploy/vps/stage.sh "$agent" "$expected_sha256" > .local/vps-stage
bash -n .local/vps-stage
ssh -T -o BatchMode=yes -o StrictHostKeyChecking=yes -o UpdateHostKeys=no \
    -o ForwardAgent=no -o ClearAllForwardings=yes -o ControlPath=none \
    "$verified_host" 'bash -s' < .local/vps-stage
```

5. Staging checks the digest again before granting execute permission,
   verifies the units, creates a root-only seed on the device and leaves
   the timer disabled. On interruption, inspect the partial installation
   in place. Never overwrite an existing identity. Compare the installed
   agent and unit digests, run `systemctl daemon-reload` and verify effective
   limits, file paths and absence of drop-ins. Test `sample vps` with an
   unprivileged user and compare counters privately to native tools.
   Check `signed-sample vps` with the same sandbox and stdin as the
   service, discarding stdout.
6. Recheck the active deployment, latest version and binding names immediately
   before registration. Stop if they changed. On the host feed the seed from
   `/etc/infra-vps/device.key` to the verified binary's `public-key` command
   on stdin. Pipe only its validated 64 lowercase hex output privately to the
   configured Wrangler single-secret operation for `VPS_KEY` on
   `infra-telemetry`. Never log either key. Avoid bulk replacement. Verify one
   new active version with unchanged module digest, runtime, D1 and all prior
   binding metadata including `THINKPAD_RELEASE`. On an ambiguous result,
   inspect the live version before any further action. Never roll back the
   whole Worker to pause a node.

## Verify activation

The previously installed timer fired after 15s and then relative to the last
**activation**, not completion. INFRA-29 changes only the source [timer](../deploy/vps/infra-vps.timer)
to one five-minute UTC grid with 1s coalescing, zero randomized delay, no
startup/boot trigger and no persistent replay. `DeferReactivation=yes` needs
**systemd 257+**: re-arm after completion, not per missed tick. The first-install
stager checks the running manager version and analyzer's version header
(including its parenthesized package version, if present) before writes.
Both must be recognized stable releases: numeric upstream, or a numeric Debian
revision optionally followed by a stable update suffix such as `~deb13u1`.
A prerelease, unknown format, mismatched header/package major or old version
on either side is a **hold**. Keep the old installed timer, do not remove
the directive or upgrade packages as a workaround. A single [oneshot
unit](../deploy/vps/infra-vps.service) serializes runs. Systemd supplies the
root-owned seed on stdin to a dynamic user. Each run has a 20 second start
timeout, 10% of one CPU, 32 MiB RAM, no swap, eight tasks, nice 15 and idle I/O.

```sh
systemctl is-enabled infra-vps.timer
systemctl list-timers infra-vps.timer
systemctl show infra-vps.service -p Result -p ExecMainStatus -p ExecMainExitTimestamp \
    -p CPUUsageNSec -p MemoryPeak -p CPUQuotaPerSecUSec -p MemoryMax
```

**Offline CI:** the [required 257+ timer-pair job](THINKPAD_PILOT.md#required-ci-verifier-for-both-linux-kits-infra-32)
validates the Git VPS pair in an isolated root using a real locked build of
infra-agent, the UTC calendar parser and targeted negative controls. It does
not verify the VPS manager, credentials, installed drop-ins or delivery, and
does not replace the rollout checks below.

**Existing installation: hold the switch; do not run staging.** Follow the
[shared cutover and rollback gate](THINKPAD_PILOT.md#calendar-cutover-and-rollback-gate-thinkpad-and-vps).
Check the actual manager, analyzer, effective pair/drop-ins and single sender;
retain original timer bytes/digest, owner/mode and enabled/active state.
For the calendar, use the first UTC grid point **after the service last
entered inactive**, even if the timer has no last trigger. Require at least
60s since the confirmed sample **from the latest service invocation** and
strictly more than 60s until that first point. A sample before a known trigger
cannot qualify. If the trigger is explicitly unset, independently match the
accepted observation to the latest invocation; an older row or service exit
alone is not proof. Missing or ambiguous linkage means hold. A later grid
point is not a substitute. For the old VPS relative
timer, the 5min anchor is service **activation**, not completion; an overdue
repeat and the +15s timer-start trigger can be close even after waiting 300s.
Do not switch without a demonstrated interruption-safe return path. A failed
service, cold boot or unknown timestamps are not a fresh start to exploit.
A mixed disk/manager revision after rename is a hold, not an instruction to
reload: reload affects other timers too. Do not change keys, service, binary,
binding, enablement or history to make timing checks pass.

Compare each successful exit to the timer trigger and read only timestamps in D1.
See [offline timing evidence](MACHINE_TELEMETRY.md#cadence-evidence); follow up
with accepted timestamps for a full rolling day. Two good samples do not
establish M6 coverage.

```sql
SELECT observed FROM machine_metrics WHERE node='vps' ORDER BY observed DESC LIMIT 2;
SELECT node, observed FROM machine_status WHERE node IN ('vps','mac','thinkpad-e480');
```

Require two accepted rows about 300 seconds apart and continuing updates on
the other nodes. D1 stores device observation time. The successful process exit
bounds the time of the HTTP acknowledgement. Compare host and service health
to baseline during both runs. On regression, immediately follow the pause
procedure and recheck health. Keep raw evidence out of Git.
