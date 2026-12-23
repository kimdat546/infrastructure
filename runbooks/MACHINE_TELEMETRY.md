# Machine telemetry

See the [ThinkPad pilot](THINKPAD_PILOT.md) for the separate updater, signed audit intake, installer and acceptance gates.

## What is available

[Machines](https://infra.hypercoding.dev/machines/) accepts a local JSON sample in a signed-in browser session. Import runs in memory. A local file takes precedence over the remote reading for that device until removed. Reload or navigate away to discard it. Local input has no authenticated provenance. After 15 minutes a sample is labeled stale. Missing measurements remain unknown.

**Live status 2026-12-19 (observed):** telemetry v2 is applied and deployed (D1 `infra-machines` tables `machine_status`, `machine_metrics`, `telemetry_meta`, `agent_audit`; receiver `infra-telemetry` from `9c1f762`). Three devices report every five minutes with signed schema 2 samples: `mac` (per-user LaunchAgent on the owner's Mac, [below](#macos-launchagent)) and `thinkpad-e480` (systemd timer and signed updater, [ThinkPad live status](THINKPAD_PILOT.md#live-status-on-2026-12-19-installed-observed)) and [`vps`](VPS_TRACKING.md) (systemd timer only). The receiver holds public keys in `MAC_KEY`, `THINKPAD_KEY` and `VPS_KEY`. Only the separate ThinkPad update path uses `THINKPAD_RELEASE`. No ACL, DNS or Access change. Do not point an agent at an unverified hostname. Existing wildcard routes are unrelated.

## Local observation

Use a normal user account. A native build requires the locked Rust dependencies and the host toolchain. The Linux x86-64 static build uses the existing ring version and can be verified independently. From the repository root run

```sh
cargo build --release --locked --offline -p infra-native --bin infra-agent
target/release/infra-agent sample lab
```

On a verified Debian host choose its intended label and write a private temporary file. Use a fresh filename. Do not commit samples.

```sh
umask 077
mkdir -p .local
(umask 077 && set -C && target/release/infra-agent sample vps > .local/vps.json)
```

The other labels are `thinkpad-e480` on Debian and `mac` on macOS. The provided Linux executable is unsuitable for macOS or ARM; build `aarch64-apple-darwin` for the Mac (see [macOS LaunchAgent](#macos-launchagent)). The macOS parsers were run for real on the owner's Apple Silicon Mac on 2026-12-19 (`infra-agent sample mac`, dry run, nothing sent) and are covered by unit tests on output captured there (`crates/infra-native/tests/fixtures/macos`, addresses replaced). Linux pressure and temperature parsers have synthetic fixtures only; check them on the ThinkPad during the ordinary-user check.

`sample <node>` is the dry-run mode on every platform: it prints one JSON body and never reads a key or opens a network connection. `signed-sample <node>` (key on stdin) prints the signed envelope, also without sending.

| Field | Definition |
|---|---|
| schema, node, observed | Schema 2 (agent since telemetry v2; the receiver still accepts schema 1), fixed node label, observed Unix seconds |
| cpu_bp | Basis points of busy CPU between samples. Linux excludes idle and I/O wait, avoids double-counting guest time. macOS uses the last aggregate top reading. |
| memory_bytes | Total and available bytes. Linux MemAvailable, macOS free plus inactive pages as an approximation. |
| root_bytes | Root filesystem total and available bytes from df using 1024-byte blocks. Reserved space can affect the unavailable share. |
| network_bps | Received and transmitted **bytes** per second over the sample interval. Linux excludes loopback and may include virtual interfaces. Mac uses en link rows. Resets or missing counters can produce null. |
| uptime_s | Seconds since boot |
| load_x100 *(v2)* | 1, 5 and 15-minute load averages × 100. Linux `/proc/loadavg`, macOS `sysctl vm.loadavg`. |
| swap_bytes *(v2)* | `[used, total]` bytes (note: the reverse order of memory_bytes). Linux SwapTotal−SwapFree, macOS `sysctl vm.swapusage`. `[0,0]` means no swap configured or in use. |
| psi_bp *(v2, Linux)* | Pressure stall information from `/proc/pressure/{cpu,memory,io}` in basis points of time stalled: `cpu` = `some` avg10/avg60/avg300; `memory` and `io` = `some` avg10/60/300 then `full` avg10/60/300. A missing file gives null for that key (kernel without PSI, container); null on macOS. |
| temp_dc *(v2, Linux)* | Highest CPU/package temperature in tenths of °C from `/sys/class/hwmon` (`coretemp`, `k10temp`, `zenpower`, `cpu_thermal`) or `/sys/class/thermal` zones (`x86_pkg_temp`, `*cpu*`, `*soc*`); board, NVMe and battery sensors are ignored; readings outside −40…150 °C are discarded. No root. Null when nothing qualifies and on macOS (Apple Silicon exposes no unprivileged CPU temperature). |
| mem_pressure *(v2, macOS)* | `normal`, `warn` or `critical` from `sysctl kern.memorystatus_vm_pressure_level` (1/2/4, the Activity Monitor memory-pressure colors). Null on Linux (use psi_bp.memory). |
| thermal *(v2, macOS)* | `nominal`, `fair`, `serious` or `critical`: `NSProcessInfo.thermalState`, read through JavaScript for Automation (`/usr/bin/osascript -l JavaScript`), no sudo, no unsafe code in the agent. Null on Linux. |
| cpu_limit_pct *(v2, macOS)* | `CPU_Speed_Limit` from `pmset -g therm`; macOS prints it only after a thermal or power event, otherwise null. |

The largest body schema 2 allows is 546 bytes (742-byte signed envelope, asserted in `apps/telemetry/qa-samples.test.ts`), so the 1024-byte body cap, the `machine_status` CHECK and the 1536-byte request cap are unchanged.

Reading overload: sustained `load_x100[1]` (5 min) above the core count, `psi_bp.memory` some avg60 ≥ 10 % or any `full` above zero, `mem_pressure` other than `normal`, swap use that keeps growing, `thermal` `serious`/`critical` or `cpu_limit_pct` < 100 all mean the machine is overloaded. Overview and Machines use the same snapshot warnings. On Linux, a reported CPU/package temperature ≥80 °C is also a warning. I/O PSI is informational, not an alert or a coverage requirement. The VPS normally exposes no temperature sensor; a missing reading there is an informational note, not incomplete coverage. Missing ThinkPad temperature or Mac thermal state remains unknown. The Machines page marks the pressure and thermal lines in the warning color; it does not alert anyone (see [Alerts](#alerts-on-hold)).

These are host-level readings. Container namespaces may limit visibility. The agent uses fixed paths and arguments. It never reads Docker sockets, application logs, process arguments, environment dumps or Dify data. No remote commands are accepted. There is no service health check for Docker or Coolify yet.

## Isolated intake verification

Run `bash scripts/validate_edge.sh` with the [dashboard prerequisites](PRIVATE_DASHBOARD.md). The tests generate disposable Ed25519 identities and use an isolated Miniflare D1 instance. Linux verifies a real Rust-signed VPS observation and requires readable `/proc`. macOS runs the receiver, denial and replay checks with a signed synthetic VPS observation. The native agent rejects the VPS label on Mac by design. The test prints the native Linux sampling/signing gate as **NOT RUN** on Mac; that run is not Linux sampling evidence. The test process has no production telemetry binding. Launching the dashboard alone does not launch the receiver.

The device identity is a random private seed of 32 bytes represented as 64 hex characters, supplied on stdin. Keep private material on its device. Only `public-key` output may be provisioned at the receiver. Device keys must be distinct. The signature covers the UTF-8 bytes of the literal infra-agent-v1, a newline and the exact serialized body. The receiver validates schema and time, rejects lab, requires the matching public key and accepts only a newer timestamp at least 60 seconds after the previous one. It rejects future drift over 60 seconds and samples older than five minutes. One latest row per node is kept in `machine_status`, and each accepted sample is also appended to `machine_metrics` in the same D1 transaction (see [Retention and history](#retention-and-history)). Signing prevents forged updates, but a captured valid sample might be delivered first during its acceptance window.

## Retention and history

Owner decision 2026-12-19: keep sample history **30 days** and audit events **90 days**, deleted automatically. The account already uses all five free cron triggers, so there is **no cron or scheduled trigger**; the receiver prunes in its own request path. Offline tests cover expiry boundaries. Verify actual pruning when production records reach those ages.

- Tables: [history.sql](../apps/telemetry/history.sql) (`machine_metrics`, one row per accepted signed sample: node, observed, CPU, memory, root filesystem, network, uptime and the schema 2 overload columns `load{1,5,15}_x100`, `swap_used`, `swap_total`, `psi_cpu_bp`, `psi_memory_bp`, `psi_memory_full_bp`, `psi_io_bp` (the avg300 window, matching the five-minute interval), `temp_dc`, `mem_pressure` (0 normal, 1 warn, 2 critical), `thermal` (0 nominal … 3 critical), `cpu_limit_pct`; null for schema 1 samples; `WITHOUT ROWID`, primary key `(observed,node)`, no secondary index) and [retention-meta.sql](../apps/telemetry/retention-meta.sql) (`telemetry_meta`, one `last_prune` row). `machine_status` (formerly `latest_samples`), signature checks, the five-minute replay window and 60-second spacing are unchanged; the history insert uses the same acceptance condition and runs in one `batch` transaction with the latest-row upsert, so a 409 adds no history.
- Pruning ([retention.ts](../apps/telemetry/retention.ts)): after a request passes signature verification, the receiver calls `ctx.waitUntil(prune(...))`, so the response is not delayed. One conditional upsert on `telemetry_meta` claims the slot only if at least 3600 s have passed; D1 serializes writes, so concurrent requests cannot double-prune. The winner deletes at most 500 `machine_metrics` rows with `observed` older than 30 days and at most 500 `agent_audit` rows with `received` older than 90 days (index `audit_by_node_time`). Rows exactly at the boundary are kept. Unsigned or invalid requests never touch the meta row. Errors are swallowed and retried next hour.
- Limits of this design: pruning needs signed device traffic. If every device stops sending, nothing is deleted until the next signed request. Capacity is 500 × 24 = 12,000 rows per table per day, far above the expected inflow, so a backlog clears within hours.
- Constants live in `retention.ts` and are asserted by `apps/telemetry/retention-qa.ts` (boundaries 29/30/31 and 89/90/91 days, hourly guard, clock step back, concurrent claims, batch limit, config validation, audit node list equal to `audit.sql`). `apps/telemetry/test.ts` checks history rows per accepted sample, unchanged latest-row results, and pruning through the real receiver in `waitUntil`.

### Migration (applied 2026-12-19)

The earlier plan (apply `history.sql` + `retention-meta.sql` to live) is superseded by the single [telemetry v2 migration](#telemetry-v2-migration), which creates both tables. For a **new, empty** database apply the fresh files instead: `schema.sql`, `audit.sql`, `audit-index.sql`, `history.sql`, `retention-meta.sql`.

### Read path

The private dashboard Worker exposes `GET /api/v1/machine-history` (Access-protected, same checks as `/api/v1/machines`, SELECT only): hourly aggregates for the last seven days for every node, at most 600 rows. Averages: `cpu_bp, memory_used, memory_total, root_used, root_total, rx_bps, tx_bps, load1_x100, swap_used, swap_total, psi_cpu_bp, psi_memory_bp, psi_memory_full_bp, psi_io_bp`. Worst of the hour, so short overloads stay visible: `temp_dc_max, mem_pressure_max, thermal_max, cpu_limit_min`. Every overload field is null for hours with only schema 1 samples.

`GET /api/v1/machines` returns each node's latest stored sample unchanged (schema 1 or 2, revalidated). Clients must treat absent schema 2 fields as null; the dashboard does this with `reading()` in `apps/dashboard/src/lib/machine.ts`. A stored row that fails validation makes the endpoint fail closed (503). Before the migration it fails closed with 503; `/api/v1/machines` is unaffected. TODO: a Machines chart in the dashboard UI that uses this endpoint.

### D1 usage estimate per machine per day (estimate, not measured)

Free-plan limits used here are from the Cloudflare D1 documentation (Workers Free: 5,000,000 rows read/day, 100,000 rows written/day, 5 GB storage); not re-verified against the live account in this change. D1 counts index entries and deleted rows as rows written. Assumes 288 accepted samples and up to 48 audit events per machine per day.

| Item | Rows written | Rows read |
|---|---|---|
| Latest-row upsert | 288 | ~288 |
| History insert (same transaction, no secondary index) | 288 | ~288 |
| History prune, steady state after 30 days | 288 | ~288 |
| Audit insert (table + 2 indexes) | ~144 | ~150 |
| Audit prune, steady state after 90 days | ~144 | ~48 |
| Prune guard (one per signed request; one write per hour, shared by all machines) | 24 shared | ~336 |
| **Total** | **~1,150 (≈1.2% of free)** | **~1,400 (≈0.03% of free)** |

Telemetry v2 adds columns, not rows: row counts above are unchanged; each history row grows by about 100 bytes. Storage at steady state: about 8,640 history rows (~2 MB) and ≤4,320 audit rows (~3 MB) per machine, small against 5 GB shared with the other databases. Each dashboard history load reads ≤2,016 rows per machine (7 × 288). Three machines therefore use roughly 3.5k writes and 4k reads per day plus dashboard reads. Retries, hostile signed replays and failures can raise this; no cost guarantee. Worker request count is unchanged (pruning rides on existing requests).

## Telemetry v2 migration

Owner decision 2026-12-19: rename `latest_samples` → `machine_status` and `sample_history` → `machine_metrics` (the latter was never live, so only the source changed), keep `agent_audit` but allow node `mac`. File: [migrations/0002-telemetry-v2.sql](../apps/telemetry/migrations/0002-telemetry-v2.sql), rollback [migrations/0002-rollback.sql](../apps/telemetry/migrations/0002-rollback.sql). **Applied 2026-12-19 09:32 UTC** (see [Current deployment](#current-deployment)); rollback not applied.

What it does, in order, as one file: (1) `ALTER TABLE latest_samples RENAME TO machine_status`; (2) create `machine_metrics`; (3) create `telemetry_meta`; (4) rebuild `agent_audit`: create `agent_audit_v2` with the new CHECK, copy every row with its id, drop the old table (this also drops `audit_by_node_time`), rename, recreate the index. The file has no `BEGIN`/`COMMIT` because D1 does not accept SQL transaction statements; a D1 `batch()` is one transaction that rolls back on any error. Offline evidence ([migrate-qa.ts](../apps/telemetry/migrate-qa.ts), run by `validate_edge.sh`): on a copy of the pre-v2 live DDL with seeded rows, both inside `BEGIN/COMMIT` on `node:sqlite` and as one Miniflare D1 `batch`, the result equals the fresh schema files exactly, audit ids and payloads are preserved, a failure in the last statement leaves the old schema and rows untouched, a second run is refused, the rollback restores the old DDL, and retention prunes the renamed tables. How remote `wrangler d1 execute --file` groups statements was **not** verified against the live service in this change; the pre-checks and post-checks below detect a partial state.

During the migration window the old Workers expected `latest_samples`. No devices were enrolled then. Both Workers now use `machine_status`. A schema mismatch can cause 503 responses and lost samples because only audit events are queued. Keep the receiver compatible with both schema versions before upgrading agents.

Steps (done 2026-12-19 by the agent under the owner's "deploy đi", 15:46 ICT; kept as the procedure for rollback and re-runs):

1. Pre-check (read-only): `wrangler d1 execute infra-machines --remote --command "SELECT name FROM sqlite_master WHERE type IN ('table','index') ORDER BY name"` must show `agent_audit`, `latest_samples` (+ `audit_by_node_time`) and no `machine_*` or `telemetry_meta`. Note `SELECT count(*) FROM agent_audit` and the current receiver/dashboard version ids. Record a D1 Time Travel bookmark (`wrangler d1 time-travel info infra-machines`) as the last-resort restore point; restoring would overwrite later data and needs its own owner decision.
2. Apply: `wrangler d1 execute infra-machines --remote --file apps/telemetry/migrations/0002-telemetry-v2.sql`.
3. Immediately deploy the validated `target/telemetry/receiver.js` to `infra-telemetry`, then the dashboard Worker built from the same commit (order between the two does not matter; both are broken until deployed).
4. Post-check: the table list shows `agent_audit`, `machine_metrics`, `machine_status`, `telemetry_meta` (+ `audit_by_node_time`); `agent_audit` count unchanged; `/api/v1/machines` and `/api/v1/machine-history` return 200 in an owner session; unsigned POST still 403.
5. Rollback if any check fails: redeploy the previous receiver and dashboard versions, then apply `0002-rollback.sql` (renames back, rebuilds `agent_audit` with the old CHECK; `mac` audit rows, if any, would be dropped, so count them first and ask; `machine_metrics`/`telemetry_meta` stay, harmless). If the migration failed half-way (post-check shows a mix), compare against the expected lists above before choosing between re-running the remaining statements and the rollback file.

## Current deployment

2026-12-19, agent, owner-approved ("deploy đi" 15:46 ICT, PR #18). Source `main` [9c1f762](https://github.com/kimdat546/infrastructure/commit/9c1f762). Status: observed via API.

- **Pre-check (just before the migration):** `infra-machines` held `agent_audit`, `latest_samples` and `audit_by_node_time`, with 0 rows in each table. Time Travel bookmark before the migration: `00000003-00000000-00005146-4cb27651f4d4491122fd313fcc207988`. Restoring it would overwrite later data and needs its own owner decision.
- **Migration:** at 09:32:09 UTC `wrangler d1 execute infra-machines --remote --file apps/telemetry/migrations/0002-telemetry-v2.sql` ran in one attempt (24 rows written, `num_tables` 4). **Post-check:** `agent_audit`, `machine_metrics`, `machine_status`, `telemetry_meta` + `audit_by_node_time`, no leftover `latest_samples`/`agent_audit_v2`. `agent_audit` DDL allows `mac`. At migration time counts were 0/0/0/0, so the audit count is unchanged and there were no ids to preserve.
- **Receiver:** version **`4ea1244b-428f-4512-a63e-efff042b0f9a`** (number 2, tag `9c1f762`) was uploaded before the migration with `main_module` `receiver.js`, compat date `2026-07-30` and binding `MACHINES` inherited (the only binding; no device key secrets exist). It was promoted to 100% at 09:32:25 UTC, 12 s after the migration. Live `receiver.js` is 10717 bytes, SHA-256 `8baa2e954c695ea898b2e91a9df55a24c3ba30953c9f4086db5c4ac8ab2de373`, byte-identical to the build. Hostname `telemetry.hypercoding.dev` (custom domain, previews off), workers.dev off.
- **Dashboard:** version `6266af44` at 09:32:28 UTC, see [dashboard runbook](PRIVATE_DASHBOARD.md#current-deployment).
- **Live checks:** a malformed POST to `/v1/samples` got 400 and a GET got 403. A well-formed schema 2 `mac` envelope (dry-run body from `infra-agent sample mac`, zero signature) got **403**. That means the live receiver parsed schema 2 and refused it because `MAC_KEY` was not yet set. Afterwards all four tables still had 0 rows. `/api/v1/machines` and `/api/v1/machine-history` returned 302 to Access without a session. The signed-in 200 check is **[chờ chủ]**.
- **Device registration (observed on 2026-12-19).** Versions 3–5 added `MAC_KEY`, `THINKPAD_KEY` and `THINKPAD_RELEASE`. See the [earlier deployment record](https://github.com/kimdat546/infrastructure/blob/d1f022193fcfca932bcbf9f0f196dcd587eeba55/runbooks/MACHINE_TELEMETRY.md#current-deployment). [VPS enrollment](VPS_TRACKING.md) added only `VPS_KEY` in version 6. The receiver module stayed byte-identical. Preserve all current bindings during any code rollback. Restoring the original unkeyed version would stop all senders.
- **Rollback:** receiver `18ace541-0ec3-448b-a568-e810fbcd1f2f` (number 1, 2026-12-18, writes `latest_samples`) and dashboard `f675f850-06e3-4e24-b21b-717cdd38506c`. Deploy both first, then apply `0002-rollback.sql`. Recount Mac audit rows first and obtain owner approval for any data loss.

## macOS LaunchAgent

**Installed and running since 2026-12-19 09:44 UTC (observed).** Staged earlier with `deploy/mac/install.sh install --no-load`; public key `9ed10cf72e4d0089181583f27d3f15df427ca37700c5b690a267cf3a0e93cc8e` registered as `MAC_KEY` on `infra-telemetry` (version `df63a70e`); loaded with `launchctl bootstrap gui/$(id -u) ~/Library/LaunchAgents/dev.hypercoding.infra-agent.plist`. Installed binary SHA-256 `98bdd204…dde79ed`. `launchctl print` showed `last exit code = 0`, `run interval = 300 seconds`; `~/Library/Logs/infra-agent.log` stayed empty; `mac` appeared in `machine_status` and `machine_metrics` within a minute. Remove: `deploy/mac/install.sh uninstall`, then `wrangler secret delete MAC_KEY --name infra-telemetry`; delete `device.key` only after that (ask the owner: key deletion).

Files: [deploy/mac/install.sh](../deploy/mac/install.sh) and the template [deploy/mac/dev.hypercoding.infra-agent.plist](../deploy/mac/dev.hypercoding.infra-agent.plist). Per-user LaunchAgent, no root, nothing outside `$HOME`: binary and key in `~/Library/Application Support/infra-agent/` (directory 700, `device.key` 600), plist in `~/Library/LaunchAgents/`, stderr in `~/Library/Logs/infra-agent.log` (one line per failed run, size depends on the installed binary and failure count). The previously installed job ran `infra-agent push mac` every 300 s and at load. The INFRA-29 template instead schedules the same command at local minutes 00, 05, …, 55 only as a background, low-priority, nice 10 process; the device seed reaches the agent on stdin via `StandardInPath`, never in arguments or environment. Each run takes about 2–3 s (`top` needs two readings one second apart).

The key uses the same Ed25519 flow as the ThinkPad: `openssl rand -hex 32` creates a 32-byte seed, `infra-agent public-key` derives the 64-hex public key; only the public key leaves the Mac. The Mac key must differ from every other device key (the receiver refuses duplicates).

Offline check on the Mac: `bash scripts/check_mac_agent.sh` builds `aarch64-apple-darwin`, runs one real dry-run sample, lints the plist, then installs and uninstalls into a throwaway `HOME` under `.local/` with `--no-load` (no `launchctl`). The earlier relative template passed native QA on 2026-12-19; native QA of the calendar template remains a separate gate.

**Mac delivery diagnostics (INFRA-38, not deployed):** For the updated
`infra-agent push mac`, each failed invocation writes one fixed-format line
to the existing LaunchAgent stderr log; an accepted send stays silent.
Example (synthetic): `mac_push utc_unix_s=1800000000 reason=http status=429`.
`utc_unix_s` is the failure-report time in whole seconds since midnight
1970-01-01 UTC, not the observation time or proof of the receiver's clock.
On macOS, `date -u -r 1800000000` displays that example in UTC.
An unavailable wall clock is printed as `unknown`, not zero.

| Reason | Evidence and limits |
| --- | --- |
| dns | Curl exit 5 or 6: could not resolve proxy/host. No name or address is recorded. |
| tcp | Exit 7: could not connect. It does not identify a firewall, port, or a particular network hop. |
| tls | Recognized curl TLS/SSL/certificate error; no certificate detail. |
| timeout | Exit 28: curl timed out. Without phase evidence this is **not** classified as DNS, TCP or TLS. |
| http | Curl completed and wrote exactly one valid three-digit HTTP status other than 204. The numeric status is the only response detail. |
| unknown | Other/absent exit, local preparation/write/wait failure, missing or malformed status. No accepted sample is inferred. |

A known transport failure takes precedence over status bytes already received.
Only a complete config write, success exit and exact `204` count as success.
Never enable verbose curl or log either child stream, endpoint, signed body,
key or headers. These logs cannot explain historical gaps, prove every missing
slot was a failed POST, or distinguish a run that never started. No retry,
backfill, schedule, sender timeout, exit-code or M6 change.
Offline replay (fake subprocess, no sender or network):
`cargo test --locked --offline -p infra-native --bin infra-agent post::tests`.

**Calendar candidate (INFRA-29, not installed):** one label, twelve
`StartCalendarInterval` dictionaries with only integer `Minute`. No
`StartInterval`, `RunAtLoad`, `KeepAlive` or kickstart. The installer already
renders the template; no change to launch domain, key, binary or priority is
needed. Twelve nominal opportunities per normal hour, not a 300-second
minimum between observations. launchd uses local civil time, not a UTC cron:
DST or timezone/clock changes can skip or repeat local minutes. On sleep,
calendar events can coalesce on wake, possibly right before another boundary.
A logged-out user agent does not run, and a running instance/long observation
can miss a tick. Do not assume launchd's handling of every array entry on
every OS release or retry skipped/409 observations. No replay loop.

**Owner checks before cutover:** run the [offline fixture](#cadence-evidence)
and native no-load QA first. Inspect installed label, GUI domain, actual
time zone, sole sender (no daemon/duplicate label) and effective schedule;
confirm time sync. Save the prior **rendered plist** bytes/digest, owner/mode
and loaded state privately; keep the binary and key untouched. Prepare/lint
the candidate with the same existing paths and compare all non-trigger
properties. Do not run the first-install/uninstall path to change a timer.
Wait for an idle job; boot out only this label, confirm no instance remains,
replace only the plist and restore the prior loaded state in the same domain.
Choose a mid-interval cutover at least 60s after the last accepted observation
and more than 60s before the next tick. If uncertain, wait another period;
do not force a run. Verify effective calendar/absence of immediate or interval
triggers, bounded sends and accepted spacing around login, wake and clock
changes on the target. **Rollback** on regression: boot out that label while
idle, restore the saved plist/digest/mode, restore only its prior state. The
old `RunAtLoad` fires at bootstrap: wait a full period since the last sample.
Do not revoke/recreate the key, replace the agent or touch another machine.

### Cadence evidence

`node --test scripts/mac-vps-cadence.test.ts` in Edge validation (Node 24,
no extra dependencies) checks the template and a synthetic rendered plist with
a strict TypeScript reader for this template's XML subset. Native no-load QA
also runs `plutil` and checks the installer's actual output. Edge tests exercise version gates, real
M6 SQL/DDL and all 300 integer cutoff phases with synthetic `mac` and `vps`
rows. The 301s drift trace is a possible relative re-anchoring scenario,
not proof either old scheduler adds process runtime. Constant +1s offsets
on a five-minute grid occupy 288 slots throughout; alternating 0/7s can give
only 144 despite 288 observations. Losing one row leaves 287 and a 600s gap.
This is timing evidence, not a placement decision; no production metrics
were queried. Check accepted (not just launched) samples and distinct slots
over a full rolling day on each node. Never infer delivery failure cause from
the timer alone; receiver 60s spacing and M6 criteria remain unchanged.

Install steps (done 2026-12-19, kept for reinstall):

1. `cargo build --release --locked --target aarch64-apple-darwin -p infra-native --bin infra-agent`, then `INFRA_AGENT_BIN=target/aarch64-apple-darwin/release/infra-agent deploy/mac/install.sh check` (dry run).
2. `INFRA_AGENT_BIN=… deploy/mac/install.sh install` creates the key if absent, writes the LaunchAgent, loads it with `launchctl bootstrap gui/$UID`, and prints the public key. To stage without starting, add `--no-load` and later run `launchctl bootstrap gui/$(id -u) ~/Library/LaunchAgents/dev.hypercoding.infra-agent.plist`.
3. Register the printed public key as the `MAC_KEY` secret on the `infra-telemetry` Worker (new secret: owner action). Until then every push gets 403 and only the log grows.
4. Verify one sample on the Machines page; `launchctl print gui/$(id -u)/dev.hypercoding.infra-agent` shows the last exit status.
5. Stop/remove: `deploy/mac/install.sh uninstall` (boots out the agent, removes plist and binary, keeps the key). Revoke by deleting `MAC_KEY`; delete `device.key` only after that.

## Alerts (on hold)

Owner decision 2026-12-19: Telegram alerts are **on hold**; nothing is implemented. Design note for later: evaluate in the receiver after a signed sample is stored (no cron; all five free cron triggers are used), with per-node state in `telemetry_meta`-like rows so one alert fires on entering and one on leaving a condition; conditions held for at least 15 minutes (three consecutive samples), e.g. `mem_pressure` ≠ normal, PSI memory some avg300 ≥ 10 %, `thermal` ≥ serious or `cpu_limit_pct` < 100, swap growth, and a stale node (no sample for 20 minutes) — the last one needs a trigger independent of the node itself. The bot token would be a new secret (owner entry) and outbound messages are a new external integration: both need owner approval.

## Operational safeguards

The [VPS runbook](VPS_TRACKING.md) covers first installation, signing,
health checks and a reversible pause. The owner confirmed one VPS. The
[earlier placement report](../reports/m6/2026-12-19-placement.md) predates
enrollment. Resource constraints still rule out development builds there.

- Before adding a sender, verify the host, architecture, native counters, time
  sync, memory pressure, resource limits and owner authorization.
- Verify the exact intake hostname, custom domain, abuse controls, request
  limits, key rotation plan and isolation from wildcard routes. Keep the
  owner-only dashboard behind Access.
- Keep `MACHINES` isolated from provider history and application databases.
  Review bindings on each deployment. Dashboard code must use SELECT only.
- Require the pinned HTTPS endpoint, bounded curl requests and a 204 response.
  Confirm ingestion in D1 and monitor the clock and host after activation.
- Stop only the affected sender on regression. Keep evidence and keys.
  Revocation or data deletion requires a separate owner decision.
