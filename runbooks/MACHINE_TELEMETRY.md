# Machine telemetry

See the [ThinkPad pilot](THINKPAD_PILOT.md) for the separate updater, signed audit intake, installer and acceptance gates.

## What is available

[Machines](https://infra.hypercoding.dev/machines/) accepts a local JSON sample in a signed-in browser session. Import runs in memory. A local file takes precedence over the remote reading for that device until removed. Reload or navigate away to discard it. Local input has no authenticated provenance. After 15 minutes a sample is labeled stale. Missing measurements remain unknown.

The Rust CLI runs once and exits. No agent is running on the owner's machines. The dedicated receiver is live with a separate MACHINES database. No device keys, ACL changes or timer are active. Do not point an agent at an unverified hostname. Existing wildcard routes are unrelated.

## Local observation

Use a normal user account. A native build requires the locked Rust dependencies and the host toolchain. The Linux x86-64 static build uses the existing ring version and can be verified independently. From the repository root run

```sh
cargo build --release --locked --offline -p infra-native --bin infra-agent
target/release/infra-agent sample lab
```

On a verified Debian host choose its intended label and write a private temporary file. Use a fresh filename. Do not commit samples.

```sh
umask 077
target/release/infra-agent sample vps > vps.json
```

The other labels are `thinkpad-e480` on Debian and `mac` on macOS. The provided Linux executable is unsuitable for macOS or ARM. macOS parsers have fixture coverage only. Validate on target hardware before rollout.

| Field | Definition |
|---|---|
| schema, node, observed | Schema 1, fixed node label, observed Unix seconds |
| cpu_bp | Basis points of busy CPU between samples. Linux excludes idle and I/O wait, avoids double-counting guest time. macOS uses the last aggregate top reading. |
| memory_bytes | Total and available bytes. Linux MemAvailable, macOS free plus inactive pages as an approximation. |
| root_bytes | Root filesystem total and available bytes from df using 1024-byte blocks. Reserved space can affect the unavailable share. |
| network_bps | Received and transmitted **bytes** per second over the sample interval. Linux excludes loopback and may include virtual interfaces. Mac uses en link rows. Resets or missing counters can produce null. |
| uptime_s | Seconds since boot |

These are host-level readings. Container namespaces may limit visibility. The agent uses fixed paths and arguments. It never reads Docker sockets, application logs, process arguments, environment dumps or Dify data. No remote commands are accepted. There is no service health check for Docker or Coolify yet.

## Isolated intake verification

Run `bash scripts/validate_edge.sh` with the [dashboard prerequisites](PRIVATE_DASHBOARD.md). The tests generate disposable Ed25519 identities and use an isolated Miniflare D1 instance. Linux verifies a real Rust-signed VPS observation and requires readable `/proc`. macOS runs the receiver, denial and replay checks with a signed synthetic VPS observation. The native agent rejects the VPS label on Mac by design. The test prints the native Linux sampling/signing gate as **NOT RUN** on Mac; that run is not Linux sampling evidence. The test process has no production telemetry binding. Launching the dashboard alone does not launch the receiver.

The proposed device identity is a random private seed of 32 bytes represented as 64 hex characters, supplied on stdin. Keep private material on its device. Only `public-key` output may be provisioned at the receiver. Device keys must be distinct. The signature covers the UTF-8 bytes of the literal infra-agent-v1, a newline and the exact serialized body. The receiver validates schema and time, rejects lab, requires the matching public key and accepts only a newer timestamp at least 60 seconds after the previous one. It rejects future drift over 60 seconds and samples older than five minutes. One latest row per node is kept, and each accepted sample is also appended to `sample_history` in the same D1 transaction (see [Retention and history](#retention-and-history)). Signing prevents forged updates, but a captured valid sample might be delivered first during its acceptance window.

## Retention and history

Owner decision 2026-12-19: keep sample history **30 days** and audit events **90 days**, deleted automatically. The account already uses all five free cron triggers, so there is **no cron or scheduled trigger**; the receiver prunes in its own request path.

- Tables: [history.sql](../apps/telemetry/history.sql) (`sample_history`, one row per accepted signed sample: node, observed, CPU, memory, root filesystem, network, uptime; `WITHOUT ROWID`, primary key `(observed,node)`, no secondary index) and [retention-meta.sql](../apps/telemetry/retention-meta.sql) (`telemetry_meta`, one `last_prune` row). `latest_samples`, signature checks, the five-minute replay window and 60-second spacing are unchanged; the history insert uses the same acceptance condition and runs in one `batch` transaction with the latest-row upsert, so a 409 adds no history.
- Pruning ([retention.ts](../apps/telemetry/retention.ts)): after a request passes signature verification, the receiver calls `ctx.waitUntil(prune(...))`, so the response is not delayed. One conditional upsert on `telemetry_meta` claims the slot only if at least 3600 s have passed; D1 serializes writes, so concurrent requests cannot double-prune. The winner deletes at most 500 `sample_history` rows with `observed` older than 30 days and at most 500 `agent_audit` rows with `received` older than 90 days (index `audit_by_node_time`). Rows exactly at the boundary are kept. Unsigned or invalid requests never touch the meta row. Errors are swallowed and retried next hour.
- Limits of this design: pruning needs signed device traffic. If every device stops sending, nothing is deleted until the next signed request. Capacity is 500 × 24 = 12,000 rows per table per day, far above the expected inflow, so a backlog clears within hours.
- Constants live in `retention.ts` and are asserted by `apps/telemetry/retention-qa.ts` (boundaries 29/30/31 and 89/90/91 days, hourly guard, clock step back, concurrent claims, batch limit, config validation, audit node list equal to `audit.sql`). `apps/telemetry/test.ts` checks history rows per accepted sample, unchanged latest-row results, and pruning through the real receiver in `waitUntil`.

### Migration (not applied)

Apply `apps/telemetry/history.sql` then `apps/telemetry/retention-meta.sql` to the dedicated `infra-machines` D1 **before** deploying the new receiver. Each file is one `CREATE TABLE IF NOT EXISTS` statement. If the receiver ships first, the history insert fails, the whole batch rolls back and samples return 503 (the latest row is not updated either). Rollback: redeploy the previous receiver module; the extra tables are harmless and can stay. Applying the migration and deploying are owner-reviewed release steps and have **not** been done.

### Read path

The private dashboard Worker exposes `GET /api/v1/machine-history` (Access-protected, same checks as `/api/v1/machines`, SELECT only): hourly averages for the last seven days for every node (`node, hour, samples, cpu_bp, memory_used, memory_total, root_used, root_total, rx_bps, tx_bps`), at most 600 rows. Before the migration it fails closed with 503; `/api/v1/machines` is unaffected. TODO: a Machines chart in the dashboard UI that uses this endpoint.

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

Storage at steady state: about 8,640 history rows (~1 MB) and ≤4,320 audit rows (~3 MB) per machine, small against 5 GB shared with the other databases. Each dashboard history load reads ≤2,016 rows per machine (7 × 288). Three machines therefore use roughly 3.5k writes and 4k reads per day plus dashboard reads. Retries, hostile signed replays and failures can raise this; no cost guarantee. Worker request count is unchanged (pruning rides on existing requests).

## Remaining authorization and engineering gates

1. Confirm owner-authorized target access, supported architecture and acceptable sampling frequency. Verify CPU, RAM and filesystem counters against native tools. Keep privileges minimal.
2. Review the separate intake design, hostname ownership, isolation from wildcard DNS, abuse protection, request limits and key rotation. Provision only after approval. The receiver offers only a public stable manifest and no private data reads. Keep the dashboard under its existing owner-only Access policy.
3. The [isolated schema](../apps/telemetry/schema.sql) and audit tables are already bound separately as MACHINES. The dashboard issues only SELECT. D1 bindings can write, so review every deployment. Never share the provider history database or application databases.
4. The outbound push mode requires explicit INFRA_TELEMETRY_URL matching the fixed HTTPS endpoint in the source. It uses curl with no user config, no redirects and a timeout. Check a single signed delivery with a test identity before authorizing any service. A 204 is the only successful response. The actual network path, service restrictions, restart behavior and device clock drift remain unverified.
5. For rollback stop only the dedicated sender, revoke its registered public key, detach the optional dashboard binding and retain the evidence for review. Do not alter Access, existing applications or DNS as a shortcut.
