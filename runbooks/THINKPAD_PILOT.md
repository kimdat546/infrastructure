# ThinkPad pilot

## Sample POST diagnostics (INFRA-31)

Source change only; no host was inspected or updated. With this updater, an
operator already authorized to read the local journal can use:

```sh
journalctl -u infra-pilot.service -o cat --grep='^sample_post reason='
```

A line accompanies a reportable failed **sample** POST: the first result or a
change to failure, then at most one per hourly failure summary while delivery
stays failed. No line for success, local probe failure or queued **audit** POST.
A change of failure category alone does not start a report. Missing lines
do not prove successful delivery. The service may exit 0 after recording a
delivery failure. These labels never enter the signed audit row or outbox.

| Fixed reason | Evidence in this attempt |
| --- | --- |
| `process_start`, `stdin_write`, `process_wait`, `process_status` | Could not start curl, supply the complete stdin, collect its result, or obtain a numeric exit code. Wait is attempted even after a write failure; incomplete input takes precedence. |
| `dns`, `connect`, `timeout`, `tls`, `transfer` | A recognized curl exit category. This takes precedence over any HTTP status already received. It does not identify the underlying network, peer or timing cause. |
| `http_4xx`, `http_429`, `http_5xx` | Exact three-digit HTTP error status, grouped even with curl's `--fail` (exit 22). A 429 is separate; 409 does not prove a replay or a spacing violation. An inconsistent exit 0 with a 4xx/5xx is still a failure. |
| `no_http_status`, `unexpected_reply`, `unknown` | Literal curl write-out `000` without a more specific exit; another unexpected or malformed status/exit pairing; or an unmapped exit. No raw child output or response is recorded. |

Only a complete local write **and** a successful child exit **and** exactly
`204` in the write-out count as accepted. A failure to confirm delivery does
not prove the receiver made no write. Do not retry or backfill. The timer,
the 60-second receiver guard, and the existing `sample/accepted` and
`sample/delivery` audit events are unchanged. Labels are prospective, not an
explanation for a historical service exit or a missing sample.

**Offline QA:** `cargo test --locked --offline -p infra-native --bin infra-updater delivery::tests`
runs std-only diagnostics tests inside the binary harness on Unix, including
a fake child with private markers (no curl request). Linux additionally runs
`sample_post_diagnostics_do_not_enter_state_or_legacy_audit_rows` with fake
state via the unfiltered updater test command; Mac does not run the Linux
pilot path. Do not invoke `infra-updater tick` to test this change.

## Proposed timer change (INFRA-23, offline only)

Replace the single timer's activation-relative first tick and deactivation-relative
repeat with one UTC calendar: minutes 00, 05, …, 55, second 00. No 15-second
startup tick, random delay or persistent missed-run replay. The 1-second
coalescing window is not a scheduling deadline. Dispatch, agent startup and the
time of observing a sample can still vary. The nominal rate stays 12/hour.
The enrollment condition, oneshot, lock, 120-second timeout and updater do not
change. A successful timer start is not evidence of delivery.

- With no prior state, enabling just before a boundary may give a first tick
  almost immediately; just after it, almost five minutes later. Do not prime
  the change with a manual tick. A restart is not always a fresh activation.
- Require systemd **257+** with `DeferReactivation=yes`. If a tick runs over
  calendar boundaries, the service is not run in parallel; re-arm for the next
  grid point after it finishes, not for a missed point. On older versions the
  option can be ignored: **hold**, do not remove it to pass verification.
- `Persistent=no` disables on-disk catch-up across shutdown; it does not erase
  in-memory service timestamps. On [systemd 257](https://github.com/systemd/systemd/blob/v257/src/core/timer.c),
  a retained inactive timestamp can make one expiry already due on re-enable.
  Sleep with the timer armed can also produce one expiry on resume, not one
  per missed interval. A late start just before the next boundary can still
  give a short pair. This timer cannot promise 300s (or 60s) between every
  two observed samples. Do not backfill, retry or change the receiver guard.
  Clock steps/load are not covered by a hard jitter bound.
  See [systemd.timer(5)](https://www.freedesktop.org/software/systemd/man/latest/systemd.timer.html).

**Offline reproduction (INFRA-28):** `node --test scripts/thinkpad-timer.test.ts`
(Node 24, built-in SQLite). The existing Edge CI runs this command in
`bash scripts/validate_edge.sh`; no new workflow or permissions.

1. **Repository contract:** check the checked-in flat ThinkPad kit, not
   installed units or the entire system. Check one UTC source and the service
   link, both enrollment guards, fixed locked oneshot command and 120s timeout.
   Reject extra activation directives/units, resets or unreviewed syntax.
   Negative cases use mutated strings and directory entries, never a service.
2. **Calendar parser:** `systemd-analyze calendar` must run on Linux and return
   the three expected dated ticks across UTC midnight. A missing or failing
   parser fails the test. A Mac without the binary explicitly skips only the
   systemd-dependent checks; static checks and the SQL sweep still run.
3. **Unit verifier:** when local `systemd-analyze` is 257+, pass **both** files
   to `verify`, without generators or activation; warnings about either named
   unit fail. Older tools report **NOT RUN** for pair verification, not a
   parser failure or 257+ proof. A non-CI sandbox lacking `/run/systemd`
   also reports **NOT RUN**: the verifier can try to create that host directory
   even with an alternate root. Do not create it or substitute user-mode
   verification. On CI with 257+, missing runtime or failed verification is
   an error. Recheck both files on a provisioned 257+ Linux system.
   Even a passing 257+ offline check says nothing
   about the ThinkPad's running manager, effective units/drop-ins, enrollment,
   clock or accepted telemetry. The separate pre-rollout checks below remain.

The test queries the actual M6 SQL and DDL with artificial ThinkPad timestamps.
For a 4s run plus 7s delay, the old 311s repeat gives 277–278 samples per
rolling day. The replacement with a constant 1s delay gives 288 distinct
slots at all 300 integer-second cutoff phases. With alternating 0/1s offsets,
one phase has only 144 slots despite 288 samples; at 0/15s, fifteen phases do.
This demonstrates why we remove intentional jitter; actual observation times
need not match dispatch. A six-tick outage leaves 282 slots. These are
single-node timing fixtures, not a full M6 pass or a diagnosis of failed sends.

### Required CI verifier for both Linux kits (INFRA-32)

The separate `systemd-timers` job is for this **public repository** on the
standard `ubuntu-26.04` hosted runner (12-minute timeout). The three existing
jobs keep their original images; the older Edge check above is not this gate.
`bash scripts/verify_systemd_timers.sh` uses the installed analyzer, requires
a recognized stable **257+** release and an existing host `/run/systemd`, and
fails rather than skipping verification if prerequisites or checks fail.

For each timer and service, it checks the regular Git blob at checkout HEAD,
name, hash and unmodified on-disk bytes. It checks the explicit timer link and
fixed ExecStart, prints the four SHA-256s, and checks three successive UTC
elapses across midnight with the real calendar parser. A disposable
`.local/` image contains only the two pairs, selected vendor target files,
OS release metadata, the runner's flock and the real infra-agent and
infra-updater from a locked Cargo build of that same Git tree. A cold hosted
build may fetch the existing locked crates; it installs no packages, uses no
Actions cache and publishes no artifact. No key or enrollment file is needed.

`systemd-analyze --system --generators=no --man=no --recursive-errors=no`
with `--root` must verify each timer **and its named service together** with
no warnings. Four independent checks alter one copied unit at a time: a
unique unknown timer key or a missing service executable. Each must fail
the clean-pair gate with the expected diagnostic naming that unit and marker;
a warning counts even if the analyzer exits zero. A generic failure
is not evidence. Originals are restored and checked again. Nothing boots,
enables or starts a service, queries a manager or changes host files.
This verifies source in a runner image, **not** an installed timer, manager
version, runtime dependencies, effective drop-ins, delivery or M6 coverage.
A calendar-only pass is not a pair pass. Require the job result for the exact
CI SHA; do not treat this runbook or patch as a recorded runner result.

### Calendar cutover and rollback gate (ThinkPad and VPS)

**HOLD the change before touching the installed timer.** Restoring its bytes
is not the same as restoring its schedule. There is no interruption-safe
return to the old relative timer demonstrated here. Leave the original
schedule and enablement alone. Neither the CI verifier nor a passing timing
fixture is permission to switch.

For a separately reviewed rehearsal, collect the following for the **specific
timer and its linked service**, not just the calendar expression:

1. Check the running manager and analyzer (stable 257+), effective units,
   drop-ins, single activation source, enrollment/identity and service limits;
   verify both units together and preview `systemd-analyze calendar
   --iterations=5 '*-*-* *:00/5:00 UTC'`. The preview shows the expression,
   not the armed deadline. Record original bytes, digest, owner/mode, enabled
   and active states. Review pending jobs, changes and timing effects for
   **other** units: `daemon-reload` is manager-wide and can recalculate timers.
2. For the arming decision require a stopped timer, drained, successfully
   inactive service, no pending activation, synchronized UTC and comparable
   same-boot clocks. Inspect both units' state, timer `LastTriggerUSec`,
   service `InactiveEnterTimestamp` (and its monotonic counterpart), and
   the start and identity of the latest service invocation. Require independent
   confirmation of the exact sample's delivery **in that invocation**, between
   its start and exit. Reject a sample before the last known timer trigger.
   If the last trigger is explicitly unset, only an unambiguous match between
   the latest invocation and the confirmed observation can supply the missing
   link. A timestamp from an older accepted row, a successful service exit
   (the updater may exit 0 even if a POST failed), or timing proximity alone
   cannot do so. Unknown trigger state, failed service, missing or conflicting
   evidence, cold boot without comparable history, or clock step means **hold**.
3. Let **I** be the last service entry into inactive, **S** the sample time
   and **N** the decision time on that same timeline. **F** is the *first*
   five-minute UTC boundary strictly after I, not the next one after N.
   Require `N - S >= 60s` **and** `F - N > 60s` through actual rearm; if
   delay or timestamp uncertainty can cross a boundary, hold. Example: exit
   12:01:10 gives F = 12:05:00. At 12:05:20 that expiry is already due;
   choosing 12:10 would hide the risk. Waiting with the service stopped does
   not move I. These margins are necessary, **not** proof of safe rollback.

Independent Debian 13 / systemd 257.9 VM QA reported immediate dispatch of an
overdue F with `DeferReactivation=yes` and an empty timer last trigger. It
also found a close pair when restoring the old timer after waiting at least
300s: the +15s activation and a retained service-relative 5min deadline are
distinct. The ThinkPad repeat is relative to service **deactivation** (and
had randomized delay); the VPS repeat is relative to **activation**. A lock
serializes execution, not observations 60s apart. Do not use a full-period
wait as a rollback recipe. A temporary +15s/6min schedule followed by a
return near the original 5min deadline passed seven in-window VM cases but
failed under interruption. This is **lab evidence only**, not a production
procedure, a portable timing bound or an explanation for past delivery errors.

A rename can leave new bytes on disk while the manager still has the old
timer loaded; reboot or someone else's reload may pick up the new bytes.
Even an atomic rename does not make reload and rearm atomic. If interrupted,
hold and reconcile disk digest/metadata, loaded directives, jobs, both unit
states and timestamps, including other affected timers. Do not blindly
reload/rearm or guess from `is-enabled`. No `reset-failed`, disable/re-enable
cycle, stamp deletion, forced send, retries or backfill. Without a reviewed
return path covering each interruption point, do not start the cutover.

**Separate engineering proposal (not deployed):** the [VPS-only offline
prototype](VPS_TRACKING.md#offline-sender-spacing-prototype-infra-34) exercises
a durable reservation and conservative latest-possible sample time. Neither
sender uses it. After a crash, uncertain send, reboot or clock change, hold on
ambiguous state. Journal the intended/loaded timer revision and reconcile
it before any rearm. Rehearse crash/reboot at each state transition and
manager-wide reload with an unrelated armed timer before proposing rollout.
Observe future scheduled starts and accepted times separately; a full rolling
day of distinct M6 slots is still needed.

## Build 2 verified on 2026-12-20

All times below are ICT (UTC+7). Sources are GitHub Actions, the ThinkPad service and journal, Wrangler and D1.

- **00:07:00** · After [integrated CI](https://github.com/kimdat546/infrastructure/actions/runs/50514716045) passed for [`33238be`](https://github.com/kimdat546/infrastructure/commit/33238be3ab2ef66f9e614d86c50f5839db23a7e6), the operator installed the locked musl updater with [PR #27](https://github.com/kimdat546/infrastructure/pull/27). SHA-256 `f768e9ca52f56200aab1be60da9e0a922d9e7372a302c81e00c90e0834c70495`. The service was inactive, the tick lock was held and state was byte-identical across the atomic replacement. The bootstrap, timer, sandbox and keys stayed in place. The first scheduled sample reached D1 at 00:11:47.
- **00:12:58** · The [main-only signing workflow](https://github.com/kimdat546/infrastructure/actions/runs/50515704371) published [agent-2](https://github.com/kimdat546/infrastructure/releases/tag/agent-2) from the same commit. The tag, workflow source, asset digests, signature, target and expiry were verified. The agent bytes match build 1 (SHA-256 `2aeccb04ad59cd5d45b30bfabed667a0b9f0cbcaccb891089fa03a8478b21eb3`). The fix is in the updater. The installed updater verified build 2 and its isolated PrivateTmp probe passed.
- **00:13:58** · Only `THINKPAD_RELEASE` changed on `infra-telemetry`, from v6 `41474ae9` to v7 `0e42207b` at 100%. The served bytes matched the published manifest, SHA-256 `5d4da4a07fbe5f0c2f8d0995d14fda1a08524605644e21131580cc101d75c21d`. The receiver module was byte-identical. Runtime, D1 and all five binding descriptors matched v6, including `VPS_KEY`.
- **01:09:30** · The scheduled check logged `installed` from 0 to 2. D1 received a sample at 01:09:31. Both installed files matched the signed release. At **01:36:04** the journal logged `accepted` for version 2 and D1 recorded the audit event one second later. The timer was enabled and active. State was `active=2`, `previous=0`, `high=2`, `pending=0` with an empty queue. Build 1 remains quarantined.

**Recovery.** The updater falls back to bootstrap 0 if a local probe of build 2 fails. Preserve the high-water mark and all state. For an updater regression, use the locked replacement procedure below with the retained root-owned 0755 binary `/opt/infra-pilot/infra-updater.d1f0221`, SHA-256 `fc631df42bf1dc04812e39360c86e7822f64b4fd2bcb40cf3b4def96a135202b`. This older updater cannot execute slots on the noexec state mount. Expect fallback to bootstrap and verify the journal and D1. No live rollback was exercised.

## Receiver release and offer checkpoint

**2026-12-25 ICT.** Production telemetry v8 includes INFRA-51 ([PR #69](https://github.com/kimdat546/infrastructure/pull/69)); see the [release record](RELEASE.md#current-releases) for the source, apply/verify times and v7 rollback. The ThinkPad offer endpoint still returned **HTTP 200**: signed build 2 had not expired.

**Pending live check:** after **2026-12-27 00:12:55 ICT**, confirm that the endpoint returns **HTTP 204**. That production response has **not** been verified. The deployed receiver suppresses an offer from its expiry second onward; the updater treats 204 as no new offer. The installed slot keeps running. Without suppression the updater would verify expiry before comparing the build to its high-water mark and record a `manifest` event on each check. To offer a release again, sign a higher build number.

## Live status on 2026-12-19 (installed, observed)

Owner approval 2026-12-19 16:38 ICT ("tự làm hết"). Observed by the agent through `ssh thinkpad`, `gh` and `wrangler` on 2026-12-19 around 09:40–10:00 UTC.

| What | Where | Value |
|---|---|---|
| Release signing key | GitHub environment `agent-release` (main-only branch policy), secret `AGENT_RELEASE_KEY`, variable `AGENT_RELEASE_PUBLIC` | public `bb1174aa61c13989e16f91922ad04fd90294a876a52f3e231f1677937a65b0c1`; created by `scripts/setup_agent_release.sh` with Homebrew OpenSSL 4.1 (macOS LibreSSL has no Ed25519); no copy of the private key kept |
| Signed release | [agent-1](https://github.com/kimdat546/infrastructure/releases/tag/agent-1), run [50471990870](https://github.com/kimdat546/infrastructure/actions/runs/50471990870), source `9c1f762` | asset SHA-256 `2aeccb04ad59cd5d45b30bfabed667a0b9f0cbcaccb891089fa03a8478b21eb3`, manifest expires `1798278102` (2026-12-26 09:41 UTC) |
| Kit on host | `~/infra-pilot-9c1f762` (deploy/thinkpad files from `9c1f762` + bootstrap binaries) | `infra-agent` `5ae38653…539b4`, `infra-updater` `f33f1c26…6acd81` (full digests in the kit's `SHA256SUMS`) |
| Installed | `/opt/infra-pilot/{infra-agent,infra-updater}` (root 0755), `/etc/infra-pilot/{release.pub,device.key,enrolled}`, `/etc/systemd/system/infra-pilot.{service,timer}`, state in `/var/lib/private/infra-pilot` | `sudo ./install.sh install <release public hex>` |
| Device key | created on the ThinkPad by the installer (`/etc/infra-pilot/device.key`, root 0600); never left the host | public `18b7e8f2876f5bab18d39a5cf09fbd623060003f37fa814f039358cef3483e70` = `THINKPAD_KEY` |
| Receiver | `infra-telemetry` secrets `THINKPAD_KEY`, `MAC_KEY`, `THINKPAD_RELEASE` (= agent-1 `manifest.txt`, served byte-identical at `/v1/stable/thinkpad-e480`) | versions `df63a70e` (keys), `89ab9b54` (release offer); code unchanged from `4ea1244b` |
| Timer | `infra-pilot.timer` enabled and active (every 5 min); updater checks the offer hourly | first tick `accepted` at 09:45:02 UTC |

**Bootstrap build deviation.** The installed bootstrap (build 0) and updater are `x86_64-unknown-linux-musl` static-pie binaries cross-built on the Mac from `9c1f762`, not the `x86_64-unknown-linux-gnu` build named below: the Mac has no Linux glibc toolchain and the ThinkPad has no compiler. ring's C/asm is compiled freestanding (`RING_CORE_NOSTDLIBINC`, ring's own cross-build mode) and linked with `rust-lld`; see [Rebuild and verify](#rebuild-and-verify). Same source and trust root; the signed release agent-1 is the CI's gnu build and is offered to build 0. Activation failed during the first hourly check. See the [quarantine checkpoint](#quarantine-and-diagnostic-updater--2026-12-19).

**Checks (2026-12-19).** `./install.sh check` as the ordinary user passed. The sample matched native counters at the same time: `/proc/loadavg` 0.08 0.13 0.10 vs `load_x100` `[8,13,10]`; MemTotal 8031408 kB = 8224161792 B; swap `[0, 8480878592]` = SwapTotal, nothing used; root bytes = `df -B1 /`; `temp_dc` 410 vs `coretemp` 41.0 °C; PSI all zero, matching `/proc/pressure/*`; 8 cores. `infra-updater verify` accepted agent-1 with the release public key ("Authenticated ThinkPad build 1") and rejected the same manifest for a different file; `infra-updater probe` accepted the agent-1 binary (schema 2). One service tick: `Result=success`, journal `{"action":"sample","code":"accepted",…,"version":0}`; D1 `machine_status`, `machine_metrics` and `agent_audit` each got the row. Replay: a fresh signed envelope posted twice returned 204 then **409**; a signed envelope with an altered value returned **403**; an altered node label 400; unsigned POST 400. Clock synchronized (timedatectl). Docker, Dify, AdGuard, Tailscale and firewall untouched; no port opened. The old kit `~/infra-pilot-b796167` was left in place, unused.

### Quarantine and diagnostic updater · 2026-12-19

**Observed via systemd, SSH and D1.** At 10:45:52 UTC the first update logged `unhealthy` after 1424 ms. Build 0 logged `accepted` two seconds later. Build 1 is quarantined. The original journal did not record the probe error. The recovery path has removed the unreferenced slot. Observed state was `active=0`, `previous=0`, `pending=0` and `high=1`. Never replay build 1 or edit state to advance the next check.

The diagnostic updater from `main` at `d1f0221` (PR #26) was installed, SHA-256 `fc631df42bf1dc04812e39360c86e7822f64b4fd2bcb40cf3b4def96a135202b`. With the service inactive and the existing tick lock held, the operator retained the prior root-owned binary and atomically replaced only the updater. State was byte-identical across the swap. The next timer tick succeeded at 16:18:34 UTC. D1 status and history agreed on the schema 2 sample at 16:18:33 UTC. The bootstrap, unit, timer, keys and offer were unchanged.

**Reproduction.** A transient oneshot used the service identity, state mount, limits and sandbox without loading device credentials or running a tick. The signed release and public offer matched. A verified anonymous file on the state mount (0700) failed with `Exit(126)` and permission denied. That mount had `noexec` inside the unit, absent in the host namespace. The same bytes verified and passed in the unit's existing private temporary directory (0500). The bootstrap passed in both checks. This reproduces a failure specific to the execution path without changing any slot.

**Timing checks.** Prefer the next scheduled tick for end-to-end checks. The [receiver](../apps/telemetry/receiver.ts) requires samples from the same device to be at least 60 seconds apart. An extra tick within that window can log `delivery` even when systemd reports success. Check the latest accepted sample time in D1 and observe the next timer tick before treating this as an outage. Do not retry in a loop.

**Fix verified with [build 2](#build-2-verified-on-2026-12-20).** Keep signed slots in state. For each candidate, active or previous slot, authenticate the manifest and digest, then run only those verified bytes in a fresh owner-only file in the existing `PrivateTmp`. Keep the bootstrap path and all sandbox settings. If private temporary execution is unavailable, stop promotion and inspect the local failure category. Do not change mount permissions.

**Historical rollback from PR #26 to the original updater.** While the service is inactive, take the existing nonblocking exclusive lock on `/var/lib/infra-pilot/tick.lock` and recheck inactivity. Verify root ownership, mode 0755 and SHA-256 `f33f1c26a2f4e1306e1bddd4cf5dcc3601242127a1a44722966ad86e1e6acd81` of `/opt/infra-pilot/infra-updater.9c1f762`. Preserve the current updater and atomically rename a same-directory copy of the verified backup over `/opt/infra-pilot/infra-updater`. Verify the installed digest, release the lock and check the next tick and D1. Leave state, timer, credentials and the bootstrap alone. This restores the earlier diagnostics behavior and retains quarantine.

**Stop, remove, revoke.**
- Pause updates only: `sudo touch /etc/infra-pilot/pause`.
- Stop sampling: `sudo systemctl disable --now infra-pilot.timer` (wait for the running tick).
- Only after owner approval, withdraw the release offer with `wrangler secret delete THINKPAD_RELEASE --name infra-telemetry` and confirm the endpoint returns 204. See the [expiry checkpoint](#receiver-release-and-offer-checkpoint).
- Revoke the device: `wrangler secret delete THINKPAD_KEY --name infra-telemetry`; only after that remove `/etc/infra-pilot/device.key`.
- Uninstall (after stopping): `sudo rm /etc/systemd/system/infra-pilot.{service,timer} && sudo systemctl daemon-reload`, then remove `/opt/infra-pilot`, `/etc/infra-pilot` and `/var/lib/private/infra-pilot`. Those deletions remove local state and keys: ask the owner first. D1 rows age out by retention (30/90 days).
- Release key loss or rotation needs a new `AGENT_RELEASE_KEY` and a supervised replacement of `/etc/infra-pilot/release.pub` (see Lifecycle).

Earlier state (2026-12-18, Cloudflare steps 1–4, no device keys) is in the [previous revision](https://github.com/kimdat546/infrastructure/blob/9c1f7620a4248f013268ef41b2744a16ac729e7c/runbooks/THINKPAD_PILOT.md).

## Scope

The installed Linux observer and supervisor are limited to telemetry and signed updates. No remote execution, Docker access or VPS rollout. On a new target, run the ordinary-user check before installation.

## Rebuild and verify

Use the existing locked Rust and dashboard environment from [the dashboard runbook](PRIVATE_DASHBOARD.md). Keep target payloads outside Git.

```sh
cargo test --workspace --locked --offline
cargo clippy --workspace --all-targets --locked --offline -- -D warnings
bash scripts/validate_edge.sh
RUSTFLAGS='-C target-feature=+crt-static' cargo build --release --target x86_64-unknown-linux-gnu --locked --offline -p infra-native --bin infra-agent --bin infra-updater
bash scripts/check_thinkpad.sh
```

From a Mac without a Linux toolchain (used for the 2026-12-19 bootstrap): `rustup target add x86_64-unknown-linux-musl` and `rustup component add llvm-tools`, then

```sh
B=$(rustc --print sysroot)/lib/rustlib/aarch64-apple-darwin/bin
CC_x86_64_unknown_linux_musl=clang \
CFLAGS_x86_64_unknown_linux_musl='--target=x86_64-unknown-linux-gnu -ffreestanding -nostdlibinc -DRING_CORE_NOSTDLIBINC' \
AR_x86_64_unknown_linux_musl=$B/llvm-ar \
RUSTFLAGS='-C target-feature=+crt-static -C linker=rust-lld -C linker-flavor=ld.lld' \
cargo build --release --locked --target x86_64-unknown-linux-musl -p infra-native --bin infra-agent --bin infra-updater
```

Apple `ar` writes no ELF symbol index (link fails on `ring_core_*` symbols) and clang's headers defer to system libc headers for a musl target, hence `llvm-ar`, the gnu triple for the C objects and ring's no-libc-headers mode. `check_thinkpad.sh` expects the gnu build and does not run on macOS; verify such a kit on the target with `./install.sh check` and `infra-updater verify`/`probe` against a signed release.

The local test uses a disposable Ed25519 key and actual Linux binary. It checks manifest interoperability and unit syntax. Mock binaries exercise interruption, broken candidates, active-slot corruption, rollback and downgrade protection. These offline checks do not test live systemd, release fetches or sandbox behavior on the target.

## Cloudflare rollout and verification

1. Preserve owner-only Access, inherited bindings, the exact hostnames and disabled preview URLs. The old HISTORY binding has been retired.
2. [Migration 0002](MACHINE_TELEMETRY.md#telemetry-v2-migration) was applied to the existing D1 database. Both Workers use MACHINES. The dashboard issues SELECT only, although D1 bindings can write. Do not reapply the migration.
3. The dedicated receiver is live with device keys and a signed offer. Check unsigned request denial and manifest signatures. A missing THINKPAD_RELEASE returns HTTP 204 for GET /v1/stable/thinkpad-e480.
4. Verify Access redirects without a session. In the owner session compare Machines and Activity with the service journal. Preserve Access and data during recovery.
5. Keep the timer enabled. Follow the [offer checkpoint](#receiver-release-and-offer-checkpoint). Recheck tags, release runs, high-water and the current offer before selecting the next build. Verify the signed public manifest and asset before promoting the exact manifest bytes. Confirm journal `installed`, state `active` and `high`, an `accepted` event for that build and fresh D1 status and history. Delivery reports can take an hour after a successful transition.

## Telemetry v2 and the pilot

The agent now emits schema 2 (adds load average, swap, `/proc/pressure` PSI and CPU temperature on Linux; see [fields](MACHINE_TELEMETRY.md#local-observation)). The updater's local probe accepts a candidate that prints a well-formed schema 1 **or** schema 2 sample (same rules as the receiver), so an older agent build stays a valid rollback slot. Order for a live rollout: v2 migration and receiver first, then a new signed agent release; an old receiver rejects schema 2. During the ordinary-user check also compare `load_x100` with `/proc/loadavg`, `psi_bp` with `/proc/pressure/*` and `temp_dc` with `sensors`/`/sys/class/thermal`; these Linux parsers have synthetic fixtures only. The Mac uses its own per-user LaunchAgent ([macOS LaunchAgent](MACHINE_TELEMETRY.md#macos-launchagent)) and is not part of this pilot or its updater.

## Lifecycle

The five-minute timer runs a serialized oneshot under a systemd dynamic user with read-only system files and no Docker socket. It uses a root-owned bootstrap (build 0), supervisor and public release key. Device signing material comes via a systemd credential. The child and supervisor share an OS identity, so signed release code is trusted. No remote job runner exists. If adding jobs later, share the lock and keep job identities separate.

The updater polls once per hour. Publish only a reviewed immutable Linux x86-64 artifact at the fixed GitHub release tag agent-N, asset name infra-agent-linux-x86_64. Downloads require a public artifact. If the repository becomes private, pause promotion until a dedicated artifact distribution path is approved. Never put a GitHub token in a binary. Sign on a trusted operator machine with Node 24 using the release key from the kit.

```sh
node release.ts sign "$HOME/.infra-release.key" 1 infra-agent-linux-x86_64
```

Check the build ID, artifact digest and signature before publishing that single line as THINKPAD_RELEASE. Release number must increase even after a failed probe. A manifest expires in seven days for new installations. Already accepted slots are reverified by signature and hash without expiring at runtime. No new release is needed to continue sampling. Clear the offer after rollout or before expiry. Private release and device keys are separate, never stored in Git or on Cloudflare. Updater, systemd unit and trust-root changes still require supervised maintenance.

A failed local probe retains the prior version. Interrupted activation quarantines the candidate. A later local probe failure falls back to the previous verified slot or bootstrap. Network failures do not force rollback. Check journal before removing a pause marker. Keep the high-water mark and state files. A corrupted state file requires manual recovery.

## Evidence and limits

Signed audit records use a separate signature domain. They include device actor, action, build numbers, event time, elapsed milliseconds, trace ID and a fixed reason code. No free-text commands, exception dumps or identity supplied by the caller. Sample delivery transitions and hourly summaries reduce noise. The local queue retries one event per tick and retains at most 128 events for up to seven days. D1 deduplicates by device and trace. The latest 20 received events are visible to the owner with an issue filter. Retention is defined (owner, 2026-12-19): audit events 90 days and sample history (`machine_metrics`) 30 days, pruned by the receiver at most hourly in bounded batches, with no cron trigger; see [machine telemetry retention](MACHINE_TELEMETRY.md#retention-and-history). The v2 migration (which creates the history table) is applied to live D1 (2026-12-19). This is operational evidence from a trusted device, not tamper-proof attribution of AI actions. MCP execution is paused. A future dispatcher must provide authenticated actor and job correlation separately.

A healthy day would generate approximately 288 samples, 24 update checks and 24 delivery reports per device before jitter. With history and retention this is roughly 1,150 D1 rows written and 1,400 read per device per day (estimate in [machine telemetry](MACHINE_TELEMETRY.md#d1-usage-estimate-per-machine-per-day-estimate-not-measured)). Failures, retries and hostile traffic can change usage. No cost guarantee. No paid resources or external CI required for offline validation.

## GitHub Actions signing · supersedes offline release instructions

Signing setup completed for `agent-1`. The following instructions apply only to a new environment. After reviewing the changes, use a trusted owner terminal with GitHub CLI logged into github.com, Bash and OpenSSL 3. Run `bash scripts/setup_agent_release.sh` once. Requires admin access. It creates a main-only agent-release environment if absent, refuses conflicting branch policies and existing secret, stores the public hex in AGENT_RELEASE_PUBLIC and uploads a fresh PKCS8 Ed25519 key via stdin to AGENT_RELEASE_KEY. The temporary key is removed. No backup is retained. Loss of the environment requires a new key and supervised host trust-root replacement. Retain only the public hex for the installer. Do not generate a second key on the ThinkPad. Protect changes to main and review the workflow before publishing.

After the reviewed workflow and source reach main, the owner can dispatch ThinkPad agent release with the next positive build number. No push, PR or timer trigger. A read-only build produces the static binary. The separate signer checks its digest, tag sequence and public key, then publishes the asset and manifest.txt. Re-run all jobs after failure. Inspect any partial release before retrying. Verify the release with the trusted updater before separately promoting the signed manifest to THINKPAD_RELEASE. No automatic Cloudflare promotion or VPS target. The Mac is not needed for releases.


### Offline workflow inventory pin

The local inventory gate accepts only the reviewed bytes of the regular,
top-level `.github/workflows/agent-release.yml` from `535d86f` (SHA-256
`cb20f128db875a4f58063f28df57ba0c3c2403ee512ae1155ebddc81e080321b`).
Renames, symlinks, extra workflow YAML and changed bytes are rejected. A passed
inventory check does not authorize dispatch or certify GitHub environment
configuration. No trigger, permission, secret or deployment state is changed.

If the release workflow needs to change, review the exact committed diff and
verify that manual owner/main dispatch, isolated signing, pinned actions,
least-privilege permissions, and the protected environment remain intact.
Obtain renewed owner approval before updating the digest in
`crates/infra-finops-json/src/inventory.rs` from the reviewed Git blob. Re-run
the local inventory CLI and its rejection tests; do not bypass the check by
changing the digest of unreviewed work.
