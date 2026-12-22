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

### Interrupted switch or rollback: offline inspection (INFRA-37)

**HOLD in either direction.** On interruption do not resume at the next
journal line. Keep the saved original and all evidence. Distinguish the
intended revision, the effective bytes on disk (including drop-ins), the
revision actually loaded, and any queued activation. A rename proves only
a disk change. A reload may adopt unrelated units as well. Do not run a
global reload to find out, replay a start, force a sample, erase a stamp
or use an old receipt. If evidence is missing, stale, contradictory or
from another invocation/boot, report the unknown; escalate for review.

The Node 24 test in `scripts/thinkpad-timer.test.ts` (run from the repo root
with `node --test scripts/thinkpad-timer.test.ts`) is a **read-only recovery
model**, not a transaction journal on the VPS. It compares synthetic pinned
source/target revisions and a prior confirmed invocation. In both directions
it cuts before intent and after intent, rename, load, arm, fake observation,
receipt and final record. An original pair or a fully recorded target is
recognizable for inspection only. Disk/manager mismatch, unknown state and
incomplete transactions are never instructions to continue or compensate.
After arm, a crash just before a fake send and one just after it can leave
identical records; guessing “retry” duplicates the latter. Reinspection
produces no send in either history. Even a good historical calendar window
is not a new authorization, nor is a good sample a safe relative rearm.

This finite synthetic trace does not stop an already armed real timer,
model independent service execution, prove disk durability against power
loss or protect against replay of a complete old snapshot. It measures no
elapsed host time. The sender experiment below remains disconnected. A
trusted interruption-safe journal, coherent readback of manager-wide state,
and an independently demonstrated safe return path are still missing.

### Offline sender-spacing prototype (INFRA-34)

**Cutover and rollback remain HOLD.** This is a Unix integration-test module
in `infra-native`, not a CLI, startup path, installer or runtime option.
The checked-in `infra-agent push vps` still runs `observe` then `push`; no
deployed sender uses a spacing guard. Replay from the repo root:

```sh
CARGO_TARGET_DIR="$PWD/.local/target" cargo test --locked --offline -p infra-native --test vps_spacing
```

The test seeds a **synthetic previous completion**, never a live DB row or an
assumption that a first send is safe. Fixtures live only in new subdirectories
of `.local/vps-spacing-tests/`. A synchronous fake sender consumes one observed
timestamp and cannot emit again after reporting completion. The guard:

1. Exclusively creates a fixed writer file (nonblocking interprocess lock),
   syncs it and its directory, and reads a versioned, checksummed bound.
   Missing, malformed or in-flight history never bootstraps a new sender.
2. Checks both clocks on the same boot against that bound. Less than 60 actual
   seconds is a clean refusal; no polling, retries or backfill. Writes and
   syncs an in-flight record via exclusive temporary file, atomic rename and
   parent directory sync **before** an observation/send can occur. Rechecks
   the clock at observation; arbitrary reservation delay is not send time.
3. Only after the one synchronous operation has positively finished, reads
   both clocks again. This **post-completion upper bound**, not the reservation
   time or nominal timeout, conservatively bounds any local observation/send
   in that attempt. Before publishing it, check completion against each of
   the prior bound, admission and observation. Passing the adjacent pair is
   not transitive across uncertain brackets. A conflict after the callback
   returns Clock and retains both Pending and the writer; no retry. Only
   publish and sync a consistent bound before releasing the writer.
   It does not establish remote receipt or the time of D1 ingestion.

**Clock evidence (INFRA-35, experiment only).** Capture boot → monotonic
before → UTC → monotonic after → boot. Require a single nonzero boot, ordered
readings and trusted error bounds for both clocks; the fixture treats each
reported resolution as a conservative ±error in nanoseconds (1 ns to 1 ms).
Nominal resolution alone does not establish accuracy on a host. Reject on a
missing read, changed boot or monotonic resolution within a capture, reversed
time, overflow, or expanded bracket wider than 10 ms. The UTC read occurred
somewhere in the monotonic interval `[before − mono_res, after + mono_res]`.
Persist the entire **post-completion** capture as v2; do not reinterpret,
migrate or auto-seed from a v1 point record.

* Physical spacing uses **only monotonic time**. Assume monotonic advances no
  faster than 1.000500 times physical elapsed time. Require the **lower** edge
  of the new bracket minus the **upper** edge of the saved completion bracket
  to be at least 60,030,000,000 monotonic ns (exactly 60 s at that maximum
  rate). Check at admission and again at observation before the callback.
  Waiting after reservation never makes reservation time a completion bound.
* UTC can only veto. Compare elapsed intervals from both expanded captures:
  the possible UTC delta must intersect the possible monotonic delta scaled
  by [0.999, 1.001]. Use integer cross-products; no nearest rounding. A
  detected clock step/regression holds, including a bad final clock after
  the callback (Pending stays). Steps hidden inside measurement uncertainty
  or undone between reads cannot be identified by endpoints. These rate,
  resolution and latency assumptions are test inputs, **not host guarantees**.

**INFRA-36: testing the adapter, not a sender.** The portable fixture drives
the same conversion and capture code as Linux. It injects a failure at each
boot read, resolution query and timestamp read during admission, observation
and completion; malformed seconds/nanoseconds and overflow cannot become
usable values. An admission clock error retains the prior bound and writer;
an observation error leaves Pending without calling the fake sender. A
completion error leaves Pending after exactly one callback. All three block
another attempt. This is intentional, not automatic recovery.

On 64-bit x86_64/aarch64 Linux, opt in from the repo root:

```sh
CARGO_TARGET_DIR="$PWD/.local/target" cargo test --locked --offline -p infra-native --test vps_spacing -- --ignored --exact linux_clock_bracket_smoke
```

The adapter reads the kernel boot ID before and after each bracket, checking
against a process-local baseline and recording only a fixture label.
`clock_getres` and `clock_gettime` read monotonic → realtime → monotonic.
In a new private fixture only, the smoke shifts a qualified mark back 61 s
to seed a **synthetic** previous completion; all three guarded captures then
use the unshifted clocks. It checks the durable Pending state during one fake
callback and the final bound on return. No 60 s sleep, clock changes, network
or real telemetry. A young boot, unreadable boot ID, excessive latency or
inconsistent clocks may fail this optional test. A pass proves neither host
accuracy/rate nor real spacing, receipt, storage recovery or rollout safety.
On macOS run the ordinary fixture suite; it does not import the Linux ABI.

Owner-reported #52 VM evidence: no early send seen over 22 interruption points,
but the old exact equality rejected 22/24 sequential-read cases over 61 s;
three post-callback clock refusals left Pending. Replaying an old valid
same-boot record allowed another attempt after 1 ns outside the storage
assumptions. These are lab results, not production incidents. V2 does **not**
detect rollback of a valid v2 record, repair I/O faults or reclaim Busy.

**Storage and recovery assumptions:** one trusted local filesystem and stable
private directory for every writer, exclusive create, same-filesystem rename,
durable file *and directory* sync. No hostile/cooperating-process bypass,
restored old snapshots, unsynchronised filesystem replicas or out-of-band
unlink/replacement. The digest detects damage, not replay of a valid old
checkpoint. Unknown transport completion, process death or an I/O fault can
leave a writer, in-flight record or temporary file indefinitely. **Do not
clear them, infer expiry or re-seed on error.** A torn release can leave an
old writer blocking progress; a release can only follow a durable final bound
(or a refusal before observation). Availability is deliberately sacrificed.
Recovery/migration would require quiescing **all** senders and descendants,
establishing a trusted upper bound and clock continuity, and separately
reviewing a recovery protocol; none exists in this change.

The Git VPS unit uses `DynamicUser=yes`, `ProtectSystem=strict`, private temp
and no `StateDirectory=` or approved persistent writable path. Neither its
key on standard input nor temp space can serve as this journal. No access or
unit change is proposed here. Integration still needs reviewed storage and
ownership, bootstrap/recovery, a qualified runtime clock adapter, exact ordering around
the real observation and bounded transport (including child quiescence), and
power-loss/integration testing on the intended filesystem. Timer revision
reconciliation, interruption-safe rollback, manager-wide reload and M6
coverage are separate unsolved gates.
