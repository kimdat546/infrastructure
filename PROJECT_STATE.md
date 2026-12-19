# Infrastructure — current state
**2026-12-19 ICT.** This is a current evidence summary, not a historical transcript. [Master roadmap](ROADMAP.md) defines acceptance; [handoff](SESSION_HANDOFF.md) defines next work. Detailed prior evidence: [immutable history](https://github.com/kimdat546/infrastructure/blob/b458f2b61a0e6c3c4bf62c3572b3726b04ab2854/PROJECT_STATE.md); [changelog](CHANGELOG.md).

## CI and workflows · 2026-12-19 (observed via gh)
Secret-free `.github/workflows/ci.yml` runs on PRs and pushes ([PR #4](https://github.com/kimdat546/infrastructure/pull/4)); only `ci.yml` and owner-dispatched `agent-release.yml` are allowed by `inventory validate`. `billing-read-once.yml` was removed from the tree; run 50371587506 evidence stays in git history. Policy: [AGENTS.md › Chính sách tự động](AGENTS.md#chính-sách-tự-động-owner-2026-12-19).

## Dashboard PWA · source candidate · 2026-12-19
Branch `feat/dashboard-pwa` (PR into `main`) makes `apps/dashboard` installable on iOS and Android. It adds a manifest, generated icons, iOS meta tags and safe-area padding. The service worker caches only the shell (never `/api` or route HTML), shows an offline page, re-logins through Access on a redirect and asks before activating an update. Worker and `infra-api` headers are updated. Tested offline (Playwright `e2e/pwa.spec.ts`, `validate_edge.sh`). **Not deployed**; Access is unchanged. [Runbook](runbooks/PRIVATE_DASHBOARD.md#install-as-an-app-pwa).

## MCP multi-client · offline candidate · 2026-12-19
Branch `mcp/multi-client` (PR into `ci/pr-checks`): the Rust MCP core supports generic Streamable HTTP clients. It adds loopback and allowlisted redirect policy, PKCE S256, configured clients (DCR off), Access service-token headless auth with an allowlist, a per-client rate limit and per-request audit. It is **not deployed**. The live `infra-mcp-dev` is unchanged (owner-reported `read_enabled:false`, ChatGPT-only redirect). The Access steps are pending the owner: [runbook](runbooks/MCP_MULTI_CLIENT.md).

## Agent inbox · offline candidate · 2026-12-19
Branch `mcp/agent-inbox` (PR into `mcp/multi-client`): D1 `tasks`/`messages` migration (not applied) and six inbox tools gated by `INBOX_ENABLED` (default off), with identity taken from the signed client id via `INBOX_AGENTS`. Tested offline (Rust + TS/Wasm Worker on SQLite). **Not deployed**; the owner steps are in the [runbook](runbooks/MCP_MULTI_CLIENT.md#agent-inbox-owner-decision-2026-12-19--offline-source-not-deployed).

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

## M3 · offline evidence accepted for review

At PR #3 [`f816e69`](https://github.com/kimdat546/infrastructure/commit/f816e699ac8aadbad85bfa0d5babd1f36d10b0d5),
the owner reported Mac PASS for infra-core 50/50, infra-finops-json 52/52
including job_review_cli, `jobs reconcile --fixture`, inventory validation and
Rust formatting. The fixtures cover bounded review, scoped receipts and
historical/current separation. This closes the offline evidence checkpoint,
not M3 live acceptance. Real provider provenance, verified no-paid-overage
control, durable ownership and lifecycle/recovery are still open. See the
[M3 acceptance checklist](ROADMAP.md#m3-acceptance-checklist) for the distinct
owner gates. The owner reports the checklist applied cleanly and inventory
validation passed at PR #3 `a32edbc`. No execution was enabled.

## M4 · read-only machine-health fixtures accepted offline

**Owner-reported, 2026-12-19 ICT.** PR #3 [`bb2d9a8`](https://github.com/kimdat546/infrastructure/commit/bb2d9a84109adfa9c8ca18183608021c2f72059a) applied cleanly:
Mac infra-core 57/57, infra-finops-json 54/54 (including private_health_cli),
`machines health --fixture`, inventory validate and Rust formatting passed.
This answers the earlier authoring-cache gap for the CLI and process tests.
The [fixture and trust model](runbooks/M4_PRIVATE_READ_ONLY.md) covers capacity
and independent Dify and AdGuard evidence, not their real availability.
No machine connection, access change, service contact, install, schedule or
deployment occurred. Live scoped evidence and production acceptance are
still open under the [M4 checklist](ROADMAP.md#m4-acceptance-checklist).

## M5 · offline artifact and post-check evidence

**Owner-reported, 2026-12-19 ICT.** PR #3 [`75b4219`](https://github.com/kimdat546/infrastructure/commit/75b4219c27bf473634d68b01cbbf0b15427f9ddc) applied cleanly and
was pushed. On Mac, infra-core passed 67/67 and infra-finops-json 58/58
(including `release_postcheck_cli`); `releases postcheck --fixture`,
inventory validation and Rust formatting passed. This closes the
previous authoring-cache gap. The earlier artifact comparison at
`44520c1` was also validated on Mac.

The [fixture and evidence model](runbooks/M5_RELEASE_EVIDENCE.md)
checks exact synthetic candidate/known-good pins and independent
post-check/reversion receipts. It does not enact staging or rollback,
verify real health or provider provenance, or grant production authority.
The [M5 checklist](ROADMAP.md#m5-acceptance-checklist) leaves staging,
recovery and production open and separately gated. Automation is disabled.

## M6 · offline placement evidence

**Owner-reported, 2026-12-19 ICT.** [PR #3](https://github.com/kimdat546/infrastructure/pull/3) [`65fd722`](https://github.com/kimdat546/infrastructure/commit/65fd722298c9f186b7a6bbf93a389710f0e71187) applied cleanly and
passed on Mac: infra-core 72/72, infra-finops-json 60/60 (including
`placement_evidence_cli`), `placement review --fixture`, inventory
validation and Rust formatting. This closes the offline evidence checkpoint
and the prior authoring-cache gap.

The [fixture](runbooks/M6_PLACEMENT_EVIDENCE.md) checks capacity after
reserves, whole-window cash and eligible credit, protection of separate
services and bounded recovery for one fixed synthetic proposal/target.
No live capacity, balances, rates, placement, restore or spending was
verified. See the open [M6 acceptance gates](ROADMAP.md#m6-acceptance-checklist).

## ThinkPad pilot · Cloudflare live · 2026-12-18 ICT
[Source b796167](https://github.com/kimdat546/infrastructure/commit/b796167b1f632718b09186ca26b09b922737adfe) and [runbook](runbooks/THINKPAD_PILOT.md). Owner approved the dedicated D1, exact telemetry hostname, receiver and dashboard release. Both Workers serve 100% of their respective traffic. All four retrieved module hashes matched. Seven intake checks and sixteen owner-gate redirects passed. Both tables remained empty. No device key, release offer, host install, scheduled sender, paid upgrade, ACL or apex/wildcard change. Workers and D1 aggregate estimates had headroom at preflight. Actual invoiced spend unknown.
Next, verify an ordinary-user sample on ThinkPad. Keep all credentials outside Git. Require host approval before system installation and timer activation. Register only the public device key, verify a single receipt in Machines and Activity, then review retention and traffic limits before scheduling. No AI caller attribution or remote execution.

## 2026-12-18 ICT — Private dashboard

[infra.hypercoding.dev](https://infra.hypercoding.dev) runs the private dashboard from [b796167](https://github.com/kimdat546/infrastructure/commit/b796167b1f632718b09186ca26b09b922737adfe) at 100% traffic. The existing Rust Wasm v6 API is byte-identical. The TypeScript bridge serves four additional owner-only GET paths. All three downloaded module hashes matched and all 16 anonymous HTTPS checks redirected to Access. The email form returned 200. Owner sign-in was confirmed on the original release. Authenticated tests for this revision used local signed fixtures.

[Machines](https://infra.hypercoding.dev/machines/) previews local agent JSON in memory. The Rust binary supports bounded CPU, memory, disk, network and uptime samples. The static Linux x86-64 package ran in an isolated Linux environment. macOS parsing has fixture coverage only. A disposable Rust signature passed through the separate receiver to local D1. No device was connected or installed. Dedicated ingress and D1 are live with no device keys or release offer. See [machine telemetry](runbooks/MACHINE_TELEMETRY.md).

[Activity](https://infra.hypercoding.dev/activity/) shows up to 20 agent events including issues and eight separate provider observations. Only successful provider writes appear in the latter. [FinOps](https://infra.hypercoding.dev/finops/) adds a fixed snapshot of D1 row counts and R2 operations across seven full UTC days. The private STORAGE binding is separate from the trial and must be refreshed independently. No monetary values or quota balances are inferred. Keep private observations outside Git.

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
Dated read-only [baseline report](reports/finops/2026-12-18-infrastructure-baseline.json) provides historical context for inventory and billing gaps. The private Worker carries newer aggregate evidence. Do not treat historical screenshots or returned subscription prices as current quota or invoices. Latest recorded provider billing probes include GitHub 403, Cloudflare incomplete usage/403 and Vercel 404. Current invoice, cash spend, quota and Docker eligible credit remain unknown. Public standard CI compute expected zero; actual account bill not independently verified. No new private data in public preview. Git history exposure is not reversed by making repository private later.

## Open gates
- Maintain zero legacy JS/Python and independent parity fixtures; runtime/security acceptance separate; [migration plan](runbooks/RUST_MIGRATION.md).
- Frontend: cross-account denial and session-expiry review, comprehensive visual/a11y and dependency audit. All eight routes implemented; mobile scroll hint added.
- Live Rust HTTP/TLS/timeout/streaming validation and expanded boundary/security parity; authenticated API, secret handling, account/window checks.
- Quota/spending, deployment, private-network and job authorization gates remain enforced; no execution permission from demo or passing tests.
- Public-repository history and previous token revocation review; no new private reports while public.

## Agent release signing · 2026-12-18 ICT
Owner selected GitHub Actions. ThinkPad one-shot sample and archive checks passed per owner. See [signing setup](runbooks/THINKPAD_PILOT.md#github-actions-signing--supersedes-offline-release-instructions). Manual main-only workflow prepared, local signature interop and rejection tests only. No hosted run, key provisioning, main merge, release, installation or promotion. Next use trusted owner CLI for initial setup. No private keys in chat.
