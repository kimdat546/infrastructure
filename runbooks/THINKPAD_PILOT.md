# ThinkPad pilot · 2026-12-18

## Live status on 2026-12-18

Cloudflare steps 1–4 below are complete except for a fresh owner session. Do not re-provision. The dedicated infra-machines D1 is bound to both Workers. The exact telemetry.hypercoding.dev custom domain routes to infra-telemetry only, with alternate URLs disabled. The retrieved receiver.js SHA-256 is dde76f041d068a11087685b34c767f930c2fd3ee16c5c98979f82e1bc78b6110. No device keys or signed releases were published. HTTPS GET for the ThinkPad offer returned 204. Root, sample and audit GETs and two forged POSTs returned 403. Malformed sample returned 400. Database read-back confirmed zero samples and zero events. Verify a real enrolled signature after the ordinary-user check and installation approval. Keep the VPS excluded.

## Scope

Kit [b796167](https://github.com/kimdat546/infrastructure/commit/b796167b1f632718b09186ca26b09b922737adfe) is an offline-tested Linux x86-64 observer and supervisor. No live enrollment, remote execution, Docker access or VPS rollout. On the target, first run only the ordinary-user check described in [the kit](../deploy/thinkpad/HUONG-DAN.md). Compare the sample to native counters taken at the same time. Check clock, HTTPS egress and available memory. Do not send device data to an existing wildcard destination.

## Rebuild and verify

Use the existing locked Rust and dashboard environment from [the dashboard runbook](PRIVATE_DASHBOARD.md). Keep target payloads outside Git.

```sh
cargo test --workspace --locked --offline
cargo clippy --workspace --all-targets --locked --offline -- -D warnings
bash scripts/validate_edge.sh
RUSTFLAGS='-C target-feature=+crt-static' cargo build --release --target x86_64-unknown-linux-gnu --locked --offline -p infra-native --bin infra-agent --bin infra-updater
bash scripts/check_thinkpad.sh
```

The local test uses a disposable Ed25519 key and actual Linux binary. It checks manifest interoperability and unit syntax. Mock binaries exercise interruption, broken candidates, active-slot corruption, rollback and downgrade protection. These offline checks do not test live systemd, release fetches or sandbox behavior on the target.

## Cloudflare change plan

1. Obtain explicit approval for production, D1 and exact hostname. Confirm Workers Free allocation, actual remaining allowance and current dashboard version. Record previous version and binding names privately. Preserve existing Access OTP, owner-only JWT checks, secret bindings, HISTORY, STORAGE and no workers.dev or preview URLs. Do not touch the apex, wildcard, other apps or other databases.
2. Provision an empty dedicated D1 only after approval. Apply apps/telemetry/schema.sql, audit.sql and audit-index.sql separately in that order. The live database now needs the single [telemetry v2 migration](MACHINE_TELEMETRY.md#telemetry-v2-migration) (renames `latest_samples` to `machine_status`, adds `machine_metrics` and `telemetry_meta`, rebuilds `agent_audit` to allow `mac`), applied immediately before deploying the matching receiver and dashboard; it replaces the earlier history.sql/retention-meta.sql step. **[chờ chủ]**: needs the owner's "đồng ý deploy". Bind as MACHINES to both applications. The dashboard uses only SELECT. D1 bindings are write-capable. The standalone receiver has no read path for private data. Do not share provider history. Review edge abuse limits and D1 retention before leaving it enabled.
3. Use the validated target/telemetry/receiver.js module on a dedicated Worker with compatibility date 2026-07-30. Check route conflicts first. Only attach the exact telemetry.hypercoding.dev custom domain. No device keys initially. Verify HTTPS and denial of unsigned requests. A missing THINKPAD_RELEASE returns HTTP 204 for GET /v1/stable/thinkpad-e480. This public manifest must never contain credentials. The endpoint cannot authorize updates without a valid offline signature.
4. Apply the private dashboard release process and verify unchanged Access denials including /api/v1/audit. Verified owner session should see the empty audit history. Restore the last known good dashboard version and bindings if acceptance fails. Keep hostname ownership and return a locked response at intake on rollback. Preserve data. Never remove the exact host to expose a wildcard.
5. Obtain specific server installation approval. Install using the archived instructions. Register only the device **public** hex value as THINKPAD_KEY. First run one service tick and compare Machines, Activity and service journal. Check rejection of a replay and verify time, disk, CPU and RAM. Require owner approval before enabling a timer. No scheduled work has been created in this phase.

## Telemetry v2 and the pilot (2026-12-19, source only)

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

Signed audit records use a separate signature domain. They include device actor, action, build numbers, event time, elapsed milliseconds, trace ID and a fixed reason code. No free-text commands, exception dumps or identity supplied by the caller. Sample delivery transitions and hourly summaries reduce noise. The local queue retries one event per tick and retains at most 128 events for up to seven days. D1 deduplicates by device and trace. The latest 20 received events are visible to the owner with an issue filter. Retention is defined (owner, 2026-12-19): audit events 90 days and sample history (`machine_metrics`) 30 days, pruned by the receiver at most hourly in bounded batches, with no cron trigger; see [machine telemetry retention](MACHINE_TELEMETRY.md#retention-and-history). The v2 migration (which creates the history table) is not yet applied to live D1. This is operational evidence from a trusted device, not tamper-proof attribution of AI actions. MCP execution is paused. A future dispatcher must provide authenticated actor and job correlation separately.

A healthy day would generate approximately 288 samples, 24 update checks and 24 delivery reports per device before jitter. With history and retention this is roughly 1,150 D1 rows written and 1,400 read per device per day (estimate in [machine telemetry](MACHINE_TELEMETRY.md#d1-usage-estimate-per-machine-per-day-estimate-not-measured)). Failures, retries and hostile traffic can change usage. No cost guarantee. No paid resources or external CI required for offline validation.

## GitHub Actions signing · supersedes offline release instructions

After reviewing the changes, use a trusted owner terminal with GitHub CLI logged into github.com, Bash and OpenSSL 3. Run `bash scripts/setup_agent_release.sh` once. Requires admin access. It creates a main-only agent-release environment if absent, refuses conflicting branch policies and existing secret, stores the public hex in AGENT_RELEASE_PUBLIC and uploads a fresh PKCS8 Ed25519 key via stdin to AGENT_RELEASE_KEY. The temporary key is removed. No backup is retained. Loss of the environment requires a new key and supervised host trust-root replacement. Retain only the public hex for the installer. Do not generate a second key on the ThinkPad. Protect changes to main and review the workflow before publishing.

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
