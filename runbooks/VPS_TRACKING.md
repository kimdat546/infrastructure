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

Both units should be inactive (nonzero status). This persists across reboots.
Keep the key, binding and D1 data. For a healthy machine with the original
identity still registered, allow at least 60 seconds after the last sample,
then run `systemctl enable --now infra-vps.timer` and verify two deliveries.
Do not rerun staging to resume.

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

Enable only the [timer](../deploy/vps/infra-vps.timer). It fires after 15 seconds,
then every five minutes from the last activation. A single [oneshot
unit](../deploy/vps/infra-vps.service) serializes runs. Systemd supplies the
root-owned seed on stdin to a dynamic user. Each run has a 20 second start
timeout, 10% of one CPU, 32 MiB RAM, no swap, eight tasks, nice 15 and idle I/O.

```sh
systemctl is-enabled infra-vps.timer
systemctl list-timers infra-vps.timer
systemctl show infra-vps.service -p Result -p ExecMainStatus -p ExecMainExitTimestamp \
    -p CPUUsageNSec -p MemoryPeak -p CPUQuotaPerSecUSec -p MemoryMax
```

Compare each successful exit to the timer trigger and read only timestamps in D1.

```sql
SELECT observed FROM machine_metrics WHERE node='vps' ORDER BY observed DESC LIMIT 2;
SELECT node, observed FROM machine_status WHERE node IN ('vps','mac','thinkpad-e480');
```

Require two accepted rows about 300 seconds apart and continuing updates on
the other nodes. D1 stores device observation time. The successful process exit
bounds the time of the HTTP acknowledgement. Compare host and service health
to baseline during both runs. On regression, immediately follow the pause
procedure and recheck health. Keep raw evidence out of Git.
