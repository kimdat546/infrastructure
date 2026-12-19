# Infrastructure — current state
**2026-12-19 ICT.** This is a current evidence summary, not a historical transcript. [Master roadmap](ROADMAP.md) defines acceptance; [handoff](SESSION_HANDOFF.md) defines next work. Detailed prior evidence: [immutable history](https://github.com/kimdat546/infrastructure/blob/b458f2b61a0e6c3c4bf62c3572b3726b04ab2854/PROJECT_STATE.md); [changelog](CHANGELOG.md).

## CI and workflows · 2026-12-19 (observed via gh)
Secret-free `.github/workflows/ci.yml` runs on PRs and pushes ([PR #4](https://github.com/kimdat546/infrastructure/pull/4)); only `ci.yml` and owner-dispatched `agent-release.yml` are allowed by `inventory validate`. `billing-read-once.yml` was removed from the tree; run 50371587506 evidence stays in git history. Policy: [AGENTS.md › Chính sách tự động](AGENTS.md#chính-sách-tự-động-owner-2026-12-19).

## Live deployment · 2026-12-19 09:32 UTC (observed via API)
`main` 9c1f762:
- **`infra-dashboard`** `6266af44-b409-4b28-98f6-cec5f1a27896`: PWA #13, 7-day JWT #12, live provider data #17 (Cloudflare/GitHub read with `CF_READ_TOKEN`/`GH_READ_TOKEN`, 1 h Cache API) and the telemetry v2 read paths from #18. `HISTORY` is unbound.
- **`infra-telemetry`** `4ea1244b-428f-4512-a63e-efff042b0f9a`: receiver for schema 1 and 2, history and pruning.
- **D1 `infra-machines`:** migration `0002` applied. `agent_audit`, `machine_status`, `machine_metrics` and `telemetry_meta` all hold 0 rows. No device key is set.
- **`infra-dashboard-history`:** untouched (the 3 `observations` rows, per the owner) and no longer bound.
- **Checks:** modules are byte-identical to the build. Access returns 302 for anonymous and forged requests. The receiver refuses a schema 2 envelope with a bogus signature with 403.
- **Live provider refresh: not observed yet.** No signed-in request has arrived since the deploy (tail empty, no invocations). Workers analytics retention as read through the agent's wrangler OAuth: `notOlderThan` 90 d and `maxDuration` 32 d, so **30 of 30 days** is expected. The Worker's own *N of 30* is still to be recorded after the first signed-in load. **Why `/api` live data is not observed on the Worker:** every request without an Access session stops at Access with 302, the agent has no session (and must not create a service token or change Access), so the Worker's refresh only runs on the owner's first signed-in load. Local probe (2026-12-19 ~09:45 UTC): `collectCloudflare` from the same commit 9c1f762, run on the Mac with the agent's wrangler OAuth token in place of `CF_READ_TOKEN`, against the live Cloudflare API. Result: **success** in 13 calls, all 8 lists complete, GraphQL totals and history, **30 of 30 days retained** (0 unknown). Both billing probes returned denied, but that is the OAuth token's scope. Inventory counts are not recorded here (public repo). This proves the deployed Cloudflare collector works against live data. It does not prove the Worker's own `CF_READ_TOKEN`/`GH_READ_TOKEN` permissions. The GitHub half was not probed, because the agent has no `GH_READ_TOKEN` and does not substitute another credential.
- **Observed 09:49 UTC (Workers analytics, current through 09:47):** `infra-dashboard` received **no request at all after the 09:32 deploy**. That includes the owner's reported load at 16:42 ICT (09:42 UTC), which never reached the Worker; most likely it stopped at the Access login or was a cached PWA shell. A second `wrangler tail` was also empty. So `/api` live data on the Worker has **no result and no error code yet**. The reason is that no signed-in request has reached it. Owner decision 09:50 UTC: the live-data check is **deferred** (a follow-up, not a blocker).
- **Owner change after the deploy (observed 09:49 UTC):** the secrets `MAC_KEY`, `THINKPAD_KEY` and `THINKPAD_RELEASE` were added to `infra-telemetry` with `wrangler secret` at 09:44–09:46 UTC. That created versions 3–5; **`89ab9b54-c742-486d-a27d-ef970748d9c4` (number 5) is now active**. Its `receiver.js` is byte-identical to `4ea1244b` (`8baa2e95…de373`), with bindings `MACHINES` + the 3 secrets. D1 now holds signed samples: `machine_status` has 2 rows (`mac`, `thinkpad-e480`), `machine_metrics` 4 and `agent_audit` 1. Rollback note: `18ace541` has no key secrets, so rolling back to it also stops device intake. Prefer redeploying the old code as a new version with the keys inherited, unless a full stop is intended.
- **Rollback:** `f675f850` / `18ace541`, then `0002-rollback.sql` (see the telemetry note above).

[Dashboard runbook](runbooks/PRIVATE_DASHBOARD.md#current-deployment) · [telemetry runbook](runbooks/MACHINE_TELEMETRY.md#current-deployment).

## MCP multi-client · offline candidate · 2026-12-19
Branch `mcp/multi-client` (PR into `ci/pr-checks`): the Rust MCP core supports generic Streamable HTTP clients. It adds loopback and allowlisted redirect policy, PKCE S256, configured clients (DCR off), Access service-token headless auth with an allowlist, a per-client rate limit and per-request audit. It is **not deployed**. The live `infra-mcp-dev` is unchanged (owner-reported `read_enabled:false`, ChatGPT-only redirect). The Access steps are pending the owner: [runbook](runbooks/MCP_MULTI_CLIENT.md).

## Agent inbox · dropped · 2026-12-19
Owner decision: the Dot agent inbox (PR #8) is dropped and its code removed on branch `cleanup/remove-agent-inbox`. It was never deployed and its D1 migration was never applied; nothing is pending.

## M2 FinOps · offline accepted; real Billing read blocked

**2026-12-19 ICT, owner-reported.** The Billing read-once patch applied
cleanly. Cargo tests, inventory validation and the summary-check fixture
passed. Initial fmt failed; the owner pushed the format-only [9b2f68c](https://github.com/kimdat546/infrastructure/commit/9b2f68c1e6434421e5f1956d47c88f3b32eb6e41)
follow-up to PR #3. The single owner-triggered [Actions run 50371587506](https://github.com/kimdat546/infrastructure/actions/runs/50371587506) on
`ops/billing-read-once` built successfully, kept the credential masked
and exited 2: status `denied`, month `2026-12`, and null scope, SKU count,
and zero-net presence. Both HTTP 401 and 403 map to that status; the specific
status and cause are not established by the sanitized result.

**Live Billing is incomplete, blocked on owner credential remediation.**
Monthly Billing stays Unknown. Keep the ops branch unchanged; the agent does not rerun, retry or inspect
the secret. Deploys and runtime sources now follow the automation policy. See the [handoff](SESSION_HANDOFF.md#m2--live-billing-check-blocked-2026-12-19-ict).

### Local acceptance evidence

The scope-checked monthly projection and private FinOps panel are accepted offline. On Mac the owner reported the hotfix `616d5d6` applied cleanly, Cargo crate tests and the inventory CLI passed, then a format-only `cargo fmt --all` commit `4f01c08` with Rust tests still passing. Node 8/8, demo preparation, Svelte check (0 errors), both local builds and Playwright demo 4/4 plus private 5/5 passed. This is local evidence, not a production release.

The current deployed bridge still has no optional GitHub monthly evidence; an unconnected view shows Unknown. Existing inventory and detail totals are unchanged, and currency, invoices, quota and repository costs are not inferred. The owner-bound, no-store bridge contract has synthetic coverage, not a live data source. Neither a successful local run nor the denied Actions check authorizes runtime wiring, deployment, or trial changes.

M2 synthetic bridge: local Node 24 passed 7 signed HTTP/Access cases and 8
dashboard decoder cases from PR #2 base `74d0d1b`. The exact owner/FinOps v6
request may receive an allowlisted, no-store projection from an in-process
test injection; wrong or missing scope withholds billing. The repository's
default Worker passes no injection, and the deployed bridge remains unchanged.
This was an early Node-only checkpoint; the subsequent Mac run below
exercised Wasm/Workerd/Chromium locally.

M2 QA reproducibility follow-up: owner-reported Mac native origin and
eight Workerd routes passed before this patch with a separately prepared
Miniflare 3 runner. The offline script now builds the native API first and
requires a reviewed external runner lock. macOS keeps signed synthetic
receiver checks separate from Linux VPS sampling; the Linux native gate is
still mandatory on Linux. Node refresh preflight can import the pure
inventory decoder without the browser transport. Local Node: 32 passed with
one real Rust/Wasm adapter test excluded for missing artifacts. The changed
suite was subsequently run on the prepared Mac; no production state
changed.

M2 positive browser smoke was accepted locally by the owner on Mac at
`04e9e72`: the Rust fixture, signed Workerd, private Chromium FinOps and denied
refresh passed; sync fixture tests 15/15 and rustfmt also passed. Subsequent
defensive changes recheck the session before returning any private read and
validate HTTPS origins in the external QA lock metadata. Node 24: 19 passed;
the owner later reported a full edge rerun passed at `1aa7c5f`. Static lock
inspection is not an advisory scan or installed-file verification. The
deployed bridge is unchanged.

## M4 · machines reporting live · 2026-12-19 (observed)
Owner approval 2026-12-19 16:38 ICT. Both owner machines send signed schema 2 samples every five minutes to `telemetry.hypercoding.dev`, accepted into D1 `infra-machines`:
- `mac`: per-user LaunchAgent `dev.hypercoding.infra-agent` (loaded 09:44 UTC, `last exit code = 0`, empty error log). Public key registered as `MAC_KEY`.
- `thinkpad-e480`: systemd `infra-pilot.timer` (enabled 09:47 UTC) running the signed updater under a dynamic user; device key generated on the host; `THINKPAD_KEY` registered. Signed release [agent-1](https://github.com/kimdat546/infrastructure/releases/tag/agent-1) offered via `THINKPAD_RELEASE` (expires 2026-12-26 09:41 UTC). Bootstrap build 0 is a Mac cross-built musl static binary from `9c1f762` (reason in the [runbook](runbooks/THINKPAD_PILOT.md#live-status-on-2026-12-19-installed-observed)).
- Evidence (wrangler/ssh, 09:45–09:50 UTC): `machine_status` rows for both nodes with `observed` under 5 minutes old; `machine_metrics` growing per accepted sample; `agent_audit` id 1 = ThinkPad `sample accepted`. Sample matched native counters (load, memory, swap, root, temperature, PSI). Replay of an accepted envelope → 409, altered signed value → 403, unsigned → 400.
- Receiver versions: `4ea1244b` (code, separate deploy session) → `df63a70e` (device keys) → `89ab9b54` (release offer). No code, DNS, Access or ACL change; no port opened; Docker/Dify/AdGuard untouched.
- Not yet observed: the ThinkPad updater installing agent-1 at its first hourly check; the Machines/Activity pages in an owner browser session (only D1 was read). Acceptance item "Non-disruptive live evidence" in ROADMAP M4 is substantially met for host metrics; service health (Docker/Coolify) is still absent.

## M3–M6 · fixtures removed 2026-12-19; to be built for real

Observed in this repository, 2026-12-19: by owner decision the offline
fixtures for M3 (job review, receipts, reconciliation), M4 (private machine
health), M5 (release evidence, post-check) and M6 (placement) were removed
together with their `infra … --fixture` subcommands, tests and runbooks. The
earlier owner-reported Mac passes (PR #3 `f816e69`, `bb2d9a8`, `75b4219`,
`65fd722`) refer to code that no longer exists; the last revision containing
it is `5975d01`. No offline evidence for M3–M6 is current. The open live
items in [ROADMAP.md](ROADMAP.md#m3-acceptance-checklist) are the target for a
real implementation under the owner automation policy.

## M3 jobs · minimal real dispatcher · 2026-12-19 (observed via API)
Branch `mc/native-8394364548075382-1797672734900` ([PR #20](https://github.com/kimdat546/infrastructure/pull/20)): `infra job dispatch|status|cancel|abandon|list` (Rust), allowlist [`policies/jobs.json`](policies/jobs.json), journal v2 in `.local/m3-journal`, workflow `m3-probe.yml` (digest `e4a75669…902015ee`, `workflow_dispatch` only, `permissions: {}`), [runbook](runbooks/M3_JOBS.md). `inventory validate` now also accepts the pinned `m3-probe.yml`.
- Registration: GitHub had no record of the workflow (HTTP 404) while it existed only on the PR branch. One temporary echo-only `push` run registered it: [50472185323](https://github.com/kimdat546/infrastructure/actions/runs/50472185323) at `400ab31`, success. The reviewed file was restored in `74947ce`. Workflow id 460229634.
- Live run 1 (success): cid `m3-94f28ef9952dc801`, [run 50472252976](https://github.com/kimdat546/infrastructure/actions/runs/50472252976), commit `74947ce`, attempt 1, job set verified, dispatched 09:43:57Z → completed `success` 09:44:11Z, CLI exit 0. The log contains `correlation_id=m3-94f28ef9952dc801`.
- Live run 2 (timeout path): cid `m3-6f88aa7c56b96fbf`, [run 50472288987](https://github.com/kimdat546/infrastructure/actions/runs/50472288987), `sleep_seconds=240`, `--timeout-minutes 1`. Deadline reached 09:45:30Z, cancel accepted 09:45:31Z, conclusion `cancelled` 09:45:53Z, CLI exit 4. A concurrent second `dispatch` was refused with `journal_lock_held` (exit 2).
- Live run 3 (`ae6934a`): cid `m3-a3b6141ba712a248`, [run 50472503405](https://github.com/kimdat546/infrastructure/actions/runs/50472503405), 09:46:45Z → `success` 09:47:00Z, exit 0, `observed_billable_ms: 0`.
- Live run 4 (final code `71df2ca`, adds the credential-account check): cid `m3-627d95841a9dd2ee`, [run 50472696156](https://github.com/kimdat546/infrastructure/actions/runs/50472696156), 09:48:57Z → `success` 09:49:12Z, exit 0, `credential_login` = repo owner, `observed_billable_ms: 0`.
- Quota/cost: the repository is `public` (preflight via API), the runner is standard `ubuntu-24.04`, and GitHub `/timing` reported `billable.UBUNTU.total_ms = 0` for every run (registration + 4 dispatches). Incremental cash: USD 0.
- Tests (macOS): `cargo fmt --check`, workspace `clippy -D warnings`, `cargo test --workspace` (22 new job tests with simulated GitHub plus 1 inventory pin test: success, failure, deadline cancel, unconfirmed cancel, ambiguous timeout/502/429, reconcile, abandon, 422 rejected, missing/duplicate run, provenance mismatch, denials, lock, no token in journal/requests/argv) and `inventory validate` passed. Failures: none.
- Not met: private logs (public repo); journal is single-host only; artifacts are not used. See [ROADMAP › M3](ROADMAP.md#m3-acceptance-checklist).
- **Post-merge (main), 2026-12-19:** `policies/jobs.json` `allowed_refs` is now `["main"]` only (PR branch entry removed). Live run 5 on `main` `9e9670d`: cid `m3-a9bbd729afb20d3d`, [run 50477245900](https://github.com/kimdat546/infrastructure/actions/runs/50477245900), `sleep_seconds=5`, `--timeout-minutes 5`, dispatched 10:38:37Z → `success` 10:38:51Z, CLI exit 0, `jobs_verified: true`, `event: workflow_dispatch`, `head_branch: main`, `observed_billable_ms: 0`, repository `public`. Incremental cash: USD 0.

## M6 placement · first real snapshot · 2026-12-19 (observed, read-only)
[Report](reports/m6/2026-12-19-placement.md), aggregates only. Window: D1 `machine_metrics` 09:45–10:40 UTC (12–13 samples per node), so recommendations are **provisional**.
- Mac (M4, 10 cores, 24 GiB): CPU avg 14 %, peak RAM used 75 %, no swap, memory pressure/thermal normal, min free disk ~36 GB → pressure **medium**.
- ThinkPad E480 (8 threads, 7.7 GiB): CPU avg 1.8 %, peak RAM 47 % (≥ 4.09 GiB free), swap 0, PSI ≈ 0, max 48 °C, ~199 GB free; Dify (15 containers) + AdGuard running → pressure **low**.
- VPS `azdigi`: 4 vCPU, 3.8 GiB, 1.4 GiB available, swap 1.2 GiB used, disk 63 %, 26 containers → do not add load. VPS `dst`: SSH timeout → unknown.
- Cloudflare: 8 D1 DBs ~30.2 MB total; `infra-dashboard`/`infra-telemetry`/`infra-mcp-dev` deployments listed; cron 5/5 used (runbook, not re-read). Workers/D1/R2 usage analytics not read (no analytics token).
- GitHub Actions: 40 runs 08:06–10:38 UTC (CI 33 runs, 49 wall-min, max 2.0 min), all `billable_ms` 0; repo public.
- Recommendations: builds/tests → GitHub Actions; always-on light services and scheduled tasks (systemd timer) → ThinkPad (≤ 1.5 GiB extra); edge APIs → Workers/D1 Free; Mac interactive only; nothing new on `azdigi`.
- New offline tool `infra placement query|report` (`crates/infra-finops-json/src/placement.rs`, 6 unit tests). The live report above came from it on real D1 aggregates.

## M5 release tool · staging run live · 2026-12-19 (observed via API, agent run)

`infra release plan|apply|verify|rollback` is described in [runbooks/RELEASE.md](runbooks/RELEASE.md), branch `feat/m5-release-tool`. Staging Worker `infra-dashboard-staging` was created by the tool. It has no bindings, no routes, and workers.dev and previews are off at rest. It is the same dashboard build, so on workers.dev it serves only `403 request_denied` (origin check), with no data. Final full cycle on tool commit `a1e04ae`, 2026-12-19 10:08–10:13 UTC:

| Step | Result |
|---|---|
| plan | Current v1 `a84805a6` (bootstrap from `7b8ca91`, 09:46 UTC) verified as rollback target: 6/6 checks + 2 confirmation rounds |
| apply | v8 `465b55e9` uploaded with inherited bindings (none), 100%, live digests = build, 6/6 checks → `released` |
| apply `--drill broken-candidate` | v9 `3f050357` live, digests matched, body check failed in all 12 attempts → automatic rollback to v8, re-verified (digests + 6/6) → `rolled_back`, exit 3 |
| verify (drill evidence) | v8 active and healthy → ok |
| rollback (v8 evidence) | Superseded v8, restored v1, re-verified (digests + 6/6) → `restored` |
| verify (rollback evidence) | v1 active and healthy → ok |

Build at `a1e04ae` (reproducible: two clean builds byte-identical): worker.js 45012 B `592d5849…6e2252a021fa`, assets.js 273170 B `c2d2c552…7245ee856c`, api.wasm 131705 B `fd23f965…cf76631eba4`. After the run, with independent checks: workers.dev URL returns 404, `enabled=false`, `previews_enabled=false`, bindings `[]`, routes `[]`.

Failures found by the live runs and fixed (each on its own commit):
1. `content/v2?version=` ignores the version (exit 4 false drift) → per-version module read.
2. The workers.dev status read lags the close → bounded re-check.
3. Some edges still return 404 right after enabling → warm-up before probes.

Not covered on staging: Access 302 and authenticated owner read (no Access on workers.dev). Not run: any production target. Evidence JSON is in `.local/release/dashboard-staging/` (not committed). Cost: Workers Free requests and API calls only; no paid product.

## ThinkPad pilot · Cloudflare live · 2026-12-18 ICT
[Source b796167](https://github.com/kimdat546/infrastructure/commit/b796167b1f632718b09186ca26b09b922737adfe) and [runbook](runbooks/THINKPAD_PILOT.md). Owner approved the dedicated D1, exact telemetry hostname, receiver and dashboard release. Both Workers serve 100% of their respective traffic. All four retrieved module hashes matched. Seven intake checks and sixteen owner-gate redirects passed. Both tables remained empty. No device key, release offer, host install, scheduled sender, paid upgrade, ACL or apex/wildcard change. Workers and D1 aggregate estimates had headroom at preflight. Actual invoiced spend unknown.
Next, verify an ordinary-user sample on ThinkPad. Keep all credentials outside Git. Require host approval before system installation and timer activation. Register only the public device key, verify a single receipt in Machines and Activity, then review retention and traffic limits before scheduling. No AI caller attribution or remote execution.

## 2026-12-19 ICT — Dashboard deploy 2ba7cbe (superseded)

Version `f675f850` (2ba7cbe) served 08:50–09:32 UTC and is now the dashboard rollback target; see [Live deployment](#live-deployment--2026-12-19-0932-utc-observed-via-api) and CHANGELOG.

## 2026-12-18 ICT — Private dashboard

[infra.hypercoding.dev](https://infra.hypercoding.dev) runs the private dashboard from [b796167](https://github.com/kimdat546/infrastructure/commit/b796167b1f632718b09186ca26b09b922737adfe) at 100% traffic. The existing Rust Wasm v6 API is byte-identical. The TypeScript bridge serves four additional owner-only GET paths. All three downloaded module hashes matched and all 16 anonymous HTTPS checks redirected to Access. The email form returned 200. Owner sign-in was confirmed on the original release. Authenticated tests for this revision used local signed fixtures.

[Machines](https://infra.hypercoding.dev/machines/) previews local agent JSON in memory. The Rust binary supports bounded CPU, memory, disk, network and uptime samples. The static Linux x86-64 package ran in an isolated Linux environment. macOS parsing ran for real on the owner's Apple Silicon Mac (dry run, 2026-12-19) and has tests on output captured there. Telemetry v2 (live 2026-12-19 09:32 UTC): sample schema 2 with overload signals, tables renamed to `machine_status`/`machine_metrics`, migration `0002` applied, receiver `4ea1244b`; Mac LaunchAgent not installed. A disposable Rust signature passed through the separate receiver to local D1. No device was connected or installed. Dedicated ingress and D1 are live with no device keys or release offer. See [machine telemetry](runbooks/MACHINE_TELEMETRY.md).

[Activity](https://infra.hypercoding.dev/activity/) shows up to 20 agent events including issues and eight separate provider observations (deployed version; the live-data candidate replaces the observations with the latest live reading). Only successful provider writes appear in the latter. [FinOps](https://infra.hypercoding.dev/finops/) adds a fixed snapshot of D1 row counts and R2 operations across seven full UTC days. The private STORAGE binding is separate from the trial and must be refreshed independently. No monetary values or quota balances are inferred. Keep private observations outside Git.

The approved external trial is limited to seven daily slots, pinned to [8fb20c6](https://github.com/kimdat546/infrastructure/commit/8fb20c647591d349268a4ca33f4db5db928f4570). After release the pinned operator validated the live Rust module and provider aggregates in read-only mode. The first-write status in that earlier checkpoint is historical; the FinOps review does not require another trial check or run.

Earlier release passed 108 Rust tests, Clippy, fmt, Wasm checks, 21 TypeScript tests, Svelte checks, both builds, 4 demo and 4 private browser cases, local signed origin, workerd and Chromium on eight routes. An initial receiver test rejected streamed requests with no Content-Length. Bounded streaming and size checks now pass. Protected browser checks covered remote fixtures, local preview without upload and the real aggregate snapshot in an isolated runtime. No new CI workflow. See [release and recovery](runbooks/PRIVATE_DASHBOARD.md).

Before any separately authorized remote enrollment, confirm approved private access to a pilot host, validate counters there and review separate ingress and key provisioning. Keep Docker and MCP execution paused. No paid resources or general job dispatch. Target USD 0 incremental spend.

At the baseline review, npm audit reported zero vulnerabilities. A local comparison of 70 locked registry packages against 41 applicable non-withdrawn advisory records in RustSec database 79da0be found no affected versions. Reviewed declared license identifiers. These checks do not establish complete security or license compliance.

## Prior milestones

Native Rust MCP auth/protocol parity green before final source retirement: [CI 50150771909](https://github.com/kimdat546/infrastructure/actions/runs/50150771909), 77 Rust, 79 old MCP tests, 32 signed and 74 protocol cases. Last 16 JS removed; [CI 50151632442](https://github.com/kimdat546/infrastructure/actions/runs/50151632442) green on daf782a3e9427074f72477bfcf976a9b7e7ef4c2, 77 Rust, 7 TS and 4 Chromium tests, zero legacy sources and no active references. Native-only signature/protocol; no runtime or deployed Worker change. See migration runbook for gates.

MCP Rust read-tool policy: [CI 50148247268](https://github.com/kimdat546/infrastructure/actions/runs/50148247268) green on 3c147c6, 73 Rust tests, 17 independent report/denial cases. Pure policy only, no verified JWT or HTTP integration. Historical policy-only checkpoint: 16 JS remained, now zero.

Docker retirement accepted offline on 6cbf6eaccdd79c4e82498cc577484904c51546cc: [CI 50147467709](https://github.com/kimdat546/infrastructure/actions/runs/50147467709) green (72 Rust tests excluding two repeated child-process checks, 79 legacy MCP tests, 7 TypeScript tests, 4 Chromium tests, native/Wasm/check/fmt/Clippy/build). Independent frozen Docker fixtures: 27 wire, 27 credit reports, 40 rate and 22 credit vectors, 33 plan/cleanup/preflight reports; old Node oracles retained in immutable history. 44 → 16 tracked JS-family sources; all 16 are MCP. No tracked Python. Retired obsolete unmounted MCP server.ts draft, not deployed Worker. Docker list/discover Rust native bounded fixed auth/GET transport and explicit read-only CLI tested offline only. Typed native journal v2 canonical JSON/SHA-256, lock, atomic persistence and process contention/abandonment tests; legacy v1 rejected, no real data imported. No actual live Docker/FinOps HTTPS, mutation sender, production changes or compute activation. sha2 0.10.9 pinned and lock retained; security/advisory/license/toolchain review pending.

Previous FinOps retirement: [CI 50138967428](https://github.com/kimdat546/infrastructure/actions/runs/50138967428) on 4d1ae5f37fe1e9e0687356e19127e78f026caedd. 54 Rust tests, 7 TS integration/preview and 3 Chromium tests, native/Wasm, fmt/Clippy, locked builds and source-retirement checks pass. Full FinOps report and CLI offline parity: 28 independent full cases (native Node verified in CI 50138418896), 16 projection cases, mock transport. Python inventory validator equivalent stdout and negative gates verified, retired in CI 50136583791. Historical checkpoint: thirteen of 44 JS retired; 28 of 44 retired at that checkpoint; subsequent MCP source retirement accepted. No live Rust HTTPS, private API, or deploy. Prior two-route synthetic SvelteKit visual CI 50130079564; contrast minima 5.49:1 light / 7.08:1 dark on tested pairs, not full WCAG. Draft PR, no active workflow files on branch. Previous batch evidence in CHANGELOG and migration runbook.

| Area | Status | Next gate |
|---|---|---|
| GitHub | Connected; standard CI demonstrated | Real billing/quota evidence for private or potentially billable jobs; reusable bounded job path |
| Cloudflare | Inventory observed; partial billing | Validate usage response and scoped read-only Rust transport; independent invoice/quota evidence |
| Vercel | Inventory observed; billing unavailable | Read-only verified costs/usage and deployment inventory |
| Docker | Historical metadata/credit evidence; execution locked | Current eligible credit, account identity, inventory, TTL and durable receipts; paused |
| Private hosts/network | Dated inventory only | Verify safe read-only connectivity and capacity, no public admin exposure |
| Rust core | Native/Wasm tested | Live transport and security review; durable ledger/coordinator integration |
| Rust CLI | Demo, inventory validator, explicit read-only FinOps and Docker metadata (mock-tested) | Live read-only acceptance and transport security |
| SvelteKit | Eight private routes deployed behind Access | Owner OTP, full accessibility and evidence refresh |
| Deployment/observability | Workers release verified for unauthenticated denial | Owner session, telemetry, rollback and retention |
| MCP | Status verified read-only, execution off | Do not reconnect or alter runtime unless concrete need and approved gates |

## Evidence and cost
Dated read-only [baseline report](reports/finops/2026-12-18-infrastructure-baseline.json) provides historical context for inventory and billing gaps. The private Worker carries newer aggregate evidence. Do not treat historical screenshots or returned subscription prices as current quota or invoices. Latest recorded provider billing probes include GitHub 403, Cloudflare incomplete usage/403 and Vercel 404. Current invoice, cash spend, quota and Docker eligible credit remain unknown (the Docker credit snapshot `inventory/docker-sandbox.json` was removed 2026-12-19; last copy at `5975d01`). Public standard CI compute expected zero; actual account bill not independently verified. No new private data in public preview. Git history exposure is not reversed by making repository private later.

## Open gates
- Maintain zero legacy JS/Python and the remaining independent parity fixtures (FinOps, Docker wire, MCP); runtime/security acceptance separate.
- Frontend: cross-account denial and session-expiry review, comprehensive visual/a11y and dependency audit. All eight routes implemented; mobile scroll hint added.
- Live Rust HTTP/TLS/timeout/streaming validation and expanded boundary/security parity; authenticated API, secret handling, account/window checks.
- Quota/spending, deployment, private-network and job authorization gates remain enforced; no execution permission from demo or passing tests.
- Public-repository history and previous token revocation review; no new private reports while public.

## Agent release signing · 2026-12-18 ICT
Owner selected GitHub Actions. ThinkPad one-shot sample and archive checks passed per owner. See [signing setup](runbooks/THINKPAD_PILOT.md#github-actions-signing--supersedes-offline-release-instructions). Manual main-only workflow prepared, local signature interop and rejection tests only. No hosted run, key provisioning, main merge, release, installation or promotion. Next use trusted owner CLI for initial setup. No private keys in chat.
