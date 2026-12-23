# Infrastructure — master roadmap
**2026-12-19 ICT | Canonical scope, priority and acceptance gates.** See [PROJECT_STATE.md](PROJECT_STATE.md) for evidence and [SESSION_HANDOFF.md](SESSION_HANDOFF.md) for next actions.

> **2026-12-19 · Automation policy.** Every "Separate … approval" list below (M2–M6 and linked runbooks) is superseded by [AGENTS.md › Chính sách tự động](AGENTS.md#chính-sách-tự-động-owner-2026-12-19): the agent proceeds and logs, asking first only for real spend/plan upgrade/over-free-tier use, data deletion, internet exposure, new secrets/accounts, or merges to `main`. The lists remain as technical checklists. `billing-read-once.yml` was removed from the tree (evidence of run 50371587506 stays in git history); `ci.yml` runs secret-free PR checks.

[Phases](#original-phases-not-strict-sequential-dependencies) · [Milestones](#delivery-order-owners-current-product-direction) · [Open work](#chưa-làm)

## Mission
Personal Infrastructure Control Center for the owner and AI coding agents: discover and monitor existing resources; choose safe, cost-effective compute; build, test, deploy, verify and recover projects; preserve technical context across sessions. Target USD 0 incremental cash spend, never infer actual zero from missing data. Reuse available tools first. Rust-first and TypeScript are required architecture, not substitutes for a working product.

## Product boundaries

**Shared platform:** zptah/Mono owns AI orchestration, conversation and agent lifecycle; Infrastructure owns resource evidence and bounded infrastructure operations. Dot performs assigned work. No inbox or general command runner. The [delivery sequence](runbooks/SHARED_PLATFORM.md) below the existing milestones separates read, build, release and recovery authorities.

Cloudflare-first where compatible, GitHub source/CI, optional Vercel, private machines and Coolify for suitable persistent workloads; private network stays private. Dashboard is presentation only. Rust owns backend, provider adapters, policies, orchestration, CLI, native agents and tooling. SvelteKit + TypeScript owns FE; no hand-authored legacy JavaScript in the final maintained source tree. Shell/YAML/JSON/Markdown remain declarative or thin glue; generated JS and dependency internals are not legacy source. No credentials/private observations in public builds. No production change or new potentially billable jobs without required authorization/evidence.

## Original phases (not strict sequential dependencies)
| ID | Outcome | Current evidence | Completion gate |
|---|---|---|---|
| P1 | Foundation | Tested offline by inventory validation. Repository public | Versioned inventory/policies, current runbooks, reproducible validation, reviewed Git history/access, return to private when owner directs |
| P2 | FinOps & inventory | Owner verified December GitHub usage and seven-day D1 reads on [v14](runbooks/PRIVATE_DASHBOARD.md#previous-078f3acb-deployment). [Dashboard v15](runbooks/PRIVATE_DASHBOARD.md#current-deployment) shows provider amounts with a note if they do not reconcile; MonoInfra confirmed figures after sign-in. Separate Actions billing collector, invoice and quota remain unverified | Authenticated read-only evidence with source/time/units/reset; missing values explicit; quota/credit/budget verified before billable actions; GitHub/Cloudflare/Vercel/Docker gaps accounted for |
| P3 | Compute | Historical main probe and earlier cancellation verified separately. Both M3 tasks paused in #35 | Scoped reviewed job, dispatch/result/cancel/timeout, durable journal and ownership, quota/cost gates, no unsafe retry, terminal cleanup evidence |
| P4 | Private machines/network | Live verified for Mac, ThinkPad and VPS telemetry v2 | Version and connectivity verified; least-privilege allowlist and negative tests; read-only telemetry; no public admin ports; explicit approval for agent installation |
| P5 | Dashboard/observability | Live verified for PWA and option A deployment. Signed-in refresh pending | Eight usable read-only screens, authenticated data path, dated/unknown/stale/error states, accessible light/dark/mobile, bounded logs/retention and alerts |
| P6 | Deployment | Live verified for staging rollback. Production tool use owner-reported | Isolated staging build/test from immutable revision, health check, rollback and evidence; production approval separately |
| P7 | Optimization | Live verified for provisional M6 snapshot. [Synthetic telemetry restore drill](runbooks/TELEMETRY_RECOVERY.md) implemented offline; live recovery unverified | Measured workload placement with capacity, credits and failure bounds; restore drill; approved periodic reviews |

## ThinkPad delivery priority

Mac, ThinkPad and one VPS are reporting. Verify [ThinkPad update and recovery](runbooks/THINKPAD_PILOT.md) separately. Multi-AI management remains deferred.

## Delivery order (owner's current product direction)
| Milestone | Deliverable | Status | Exit evidence |
|---|---|---|---|
| M1 | Read-only dashboard and migration foundation | Accepted offline | Eight routes with honest synthetic/unknown data; reusable tables, controls and contract; frontend/browser checks; incremental Rust/TS replacement of legacy modules |
| M2 | Private authenticated MVP | Live verified for deployment and denial tests | Real read-only inventory and FinOps from reviewed Rust adapters, versioned API, explicitly approved direct private release with post-checks and rollback, auth/deny tests, no leaked data, safe unknown states; security and dependency review. See the [M2 acceptance checklist](#m2-acceptance-checklist) |
| M3 | Development orchestration | Both GitHub tasks paused. Sequential Mac requests verified locally | Bounded GitHub job dispatch with reviewed scope, logs, terminal result, durable state and policy enforcement. See the [M3 acceptance checklist](#m3-acceptance-checklist) |
| M4 | Private machines/network | Live verified for three senders | Least-privilege read-only evidence, scoped capacity and service health; protect Dify and AdGuard. See the [M4 acceptance checklist](#m4-acceptance-checklist) |
| M5 | Deployment automation | Live verified on staging, production use owner-reported | Approved staging/rollback/health check; production separately authorized. See the [M5 acceptance checklist](#m5-acceptance-checklist) |
| M6 | Resource optimization | Tested offline classifier and live verified snapshot | Evidence-based workload placement and credit accounting; Docker/MCP only when useful and gates pass. See the [M6 acceptance checklist](#m6-acceptance-checklist) |

M1 source migration milestone accepted offline: 44/44 JS removed, zero tracked legacy JS/Python; [CI 50151632442](https://github.com/kimdat546/infrastructure/actions/runs/50151632442) on daf782a3e9427074f72477bfcf976a9b7e7ef4c2. Eight synthetic UI routes tested.

## M2 acceptance checklist

- [x] **Production deployment.** [Dashboard version `6266af44`](runbooks/PRIVATE_DASHBOARD.md#previous-6266af44-deployment) includes PWA, telemetry v2 reads and option A. Cloudflare and GitHub reads use `CF_READ_TOKEN` and `GH_READ_TOKEN` with a one-hour cache. Anonymous and forged requests redirected to Access.
- [ ] **Owner verification.** Confirm a fresh snapshot, actual history coverage, no-store responses and private machine views after sign-in. Earlier login and local OAuth tests do not verify the deployed credentials.
- [x] **Versioned contract and Rust-to-browser data path, offline.** The
  [browser smoke](https://github.com/kimdat546/infrastructure/blob/04e9e727cc3d30d125dfafa04abe11d01af88178/apps/edge/finops-browser.ts)
  takes the actual Rust CLI's synthetic monthly projection through a separate
  signed local Workerd harness with inventory Wasm and the private Chromium
  panel. It checks the shown account scope, month, source observation time,
  stale label, unit separation, explicit unknown currency, and exact zero
  versus positive fractional net. No quota, invoice or repository cost is
  inferred.
- [x] **Owner/session and safe fallback, offline.** Exact FinOps opt-in is
  required for the wrapped v6 payload. Anonymous access and signed assertions
  for the wrong owner or an expired session are denied; a denied refresh
  removes previously rendered evidence.
  The versioned inventory-only response remains compatible. The smoke
  checks no-store, no unexpected harness egress, and absence of tested
  fixture markers in the generated release modules. This does not certify
  an actual Access session or data isolation on a remote target.
- [ ] **Real read-only FinOps evidence (blocked: credential denied).** The
  owner reports the one approved GitHub check, [Actions run 50371587506](https://github.com/kimdat546/infrastructure/actions/runs/50371587506),
  built successfully but returned `denied` for UTC `2026-12` and exited 2.
  No account scope, SKU count or zero-net observation was verified. Root cause
  has not been established; wait for the owner to resolve the credential
  before reconsidering any separately approved read. Billing stays Unknown;
  do not substitute synthetic data, estimate a bill, or claim quota verified.
- [ ] **Recovery.** Verify compatible bindings, API v6, denial and evidence clearing after recovery. Follow the [release procedure](runbooks/PRIVATE_DASHBOARD.md#deployment-acceptance-and-recovery).

### M2 technical checklist (formerly separate approval gates)

1. **Real Billing read (blocked; original approval consumed).** The owner
   already used the single approved personal summary GET via the
   branch-only Actions check (runbook removed 2026-12-19; historical copy at
   [`5975d01`](https://github.com/kimdat546/infrastructure/blob/5975d01/runbooks/GITHUB_BILLING_BRANCH_CHECK.md)).
   Keep `ops/billing-read-once` as-is. Its workflow file is no longer on
   review branches (removed 2026-12-19); do not recreate it, retry the
   request, or access the secret. A future
   read would require owner remediation and fresh approval for the exact
   reviewed revision, personal scope, UTC month and expected zero incremental
   spend. Preserve one summary GET, 10 seconds, 1 MiB, no retries, and
   sanitized status only. There is no authorization to activate a runtime
   Billing source, merge to the default branch or deploy.

The seven-day trial has been retired. Do not rerun or backfill it.

## M3 acceptance checklist
[Runbook and limits](runbooks/M3_JOBS.md) · GitHub checked 2026-12-20 ICT. [50477245900](https://github.com/kimdat546/infrastructure/actions/runs/50477245900) succeeded on main with the earlier probe. [50472288987](https://github.com/kimdat546/infrastructure/actions/runs/50472288987) demonstrated cancellation before main-only cutover. The new fixed `m3-core-test` has no hosted dispatch evidence.

**Local experiment, 2026-12-20 ICT.** The [Mac CLI](runbooks/M3_MAC.md) preserved the `9e24fce` receipt and verified four new 6/6 results from the unchanged blobs at `a33c7d4`. Concurrent duplicates and replay were rejected. Supervisor loss blocked further work in isolation tests. This supplies local evidence only. All hosted acceptance criteria below retain their previous status.

- [x] **Real identity, provenance and authorization.** Independently verify
  the owner, account, repository, allowed ref, exact source commit and
  workflow digest, run attempt and expected job set. Review trusted workflow
  inputs, least-privilege access and fail-closed denial of untrusted or
  mismatched inputs. Caller-supplied assertions and fixture results are not
  verified observations.
  *Met for the earlier `m3-probe` only (2026-12-19).* credential account = repository owner, repo identity and visibility via API, branch → commit, workflow digest at that commit, run `head_sha`/branch/event/path/attempt 1, expected job set, allowlisted refs/inputs refused otherwise, `permissions: {}`, no secrets.
- [ ] **Current quota, enforceable cost and durable ownership.** Verify
  account-specific included runner allowance and enforceable protection from
  paid overage for the exact workload and time window. Unknown or stale
  evidence blocks. Before any submission, require durable intent and
  reservation, exclusive ownership and replay protection that survive restart,
  concurrent attempts and ambiguous responses. Include all relevant revisions
  and attempts in the ownership check. Loss of a receipt or lease must not
  cause another dispatch, automatic re-arming, adoption by name or release
  of an unresolved reservation.
  *Tested offline, 2026-12-20.* Exact main CI and policy checks, public standard compute eligibility, separate REST capacity, one local reservation across tasks, missing-record detection and receipt-only ownership. No automatic reset after interruption. *Open.* Monthly allowance remains unknown. Only the reviewed public runner class is independent of that pool. A single host cannot fence other checkouts or recover total state loss.
- [ ] **Bounded job lifecycle, evidence and recovery.** Demonstrate authorized
  dispatch, bounded runtime, terminal result, scoped cancellation/timeout and
  recovery for the same reviewed job. Verify failed and ambiguous outcomes
  stay visible and do not trigger retries. Logs must be private, sanitized,
  size/retention bounded; any necessary artifact must have an approved
  destination, digest, audience and expiry. If the candidate cannot keep
  private logs and artifacts within that audience, stop before launch;
  do not change repository visibility to make the check pass. Production
  or dispatcher credentials must not reach the build runner. One successful
  build alone cannot close these gates.
  *Tested offline, 2026-12-20.* Fixed unit tests, restart, lost submissions, timeout before a late success, scoped cancel, attempt drift, skipped execution and final evidence checks. [PR #35](https://github.com/kimdat546/infrastructure/pull/35) blocks both tasks in the CLI and before runner allocation, including the original probe. A skipped job cannot prove execution. *Open.* GitHub exposes runner logs to public readers and the workflow cannot verify an exclusive local reservation. Preserve visibility. Verify both safeguards and the full lifecycle on the same approved job before acceptance. No general-purpose remote shell.

## M4 acceptance checklist

- [x] [D1 migration 0002](runbooks/MACHINE_TELEMETRY.md#current-deployment) applied and `infra-telemetry` deployed. Invalid signature rejected.
- [x] Mac LaunchAgent and ThinkPad systemd timer sent signed schema 2 samples to `machine_status` and `machine_metrics`.
- [x] [Retention](runbooks/MACHINE_TELEMETRY.md#retention-and-history) implemented and tested offline for 30-day sample and 90-day audit windows.
- [ ] Verify pruning on aged production data and owner-only Machines and Activity views.
- [ ] Confirm [ThinkPad](runbooks/THINKPAD_PILOT.md) automatic activation of signed `agent-1`, recovery and controlled withdrawal.
- [x] Enable [one bounded VPS sender](runbooks/VPS_TRACKING.md) with its own identity and verify signed samples. Keep development builds off this host.

## M5 acceptance checklist

[Release tool](runbooks/RELEASE.md) · [Evidence](PROJECT_STATE.md#releases)

- [x] Pinned commit, reproducible build, per-module SHA-256, account by hash, expected runtime and bindings, version upload with inherited bindings, 100% deploy (staging `infra-dashboard-staging`, tool commit `a1e04ae`).
- [x] Real post-checks on staging: active version, live digests per version, non-owner denial with no protected data, `private, no-store`; workers.dev opened only while probing and verified closed.
- [x] Automatic recovery drill on staging: broken candidate v9 superseded, verified previous v8 restored and retested; manual rollback v8 → v1 retested.
- [x] Production use of `infra release` confirmed by owner. Exact run and production recovery unverified in Git.
- [ ] Verify authenticated owner read after release. Recheck Access redirects against the same release.

## M6 acceptance checklist
**2026-12-19 progress (read-only).** The first [placement report](reports/m6/2026-12-19-placement.md) used D1 readings from Mac and ThinkPad, private host checks, Cloudflare inventory and GitHub Actions timing. It predates the single VPS enrollment. The offline classifier `infra placement query|report` has Rust unit tests. Recommendations are provisional until at least one full day of samples exists.

- [x] **First real observation snapshot and offline classifier.** Aggregate-only report in Git; `infra placement report` turns `machine_metrics` aggregates into per-node pressure and a target per workload class (CI/heavy build → GitHub Actions while public; always-on light → ThinkPad when pressure low and ≥ 2 GB free; Mac interactive only).
- [ ] **Representative window.** Verify fresh day coverage on each enrolled node (a seven-day comparison is preferable). The [offline contract](runbooks/M6_PLACEMENT.md) now distinguishes complete 5-minute coverage from a long first-to-last span. Fixture success is not live acceptance; a seven-day comparison is not the default query. Missing: Workers request/D1 write analytics, R2 usage, VPS costs, macOS PSI/temperature (not available on macOS).
- [ ] **Separate, bounded read-only evidence approval.** Pin the exact
  workload/revision, target, data sources, authorized recipient, observation
  window, limits and expected zero incremental cash. Establish actual
  capacity and reserves over representative demand, current eligible credit
  and cost exposure through the full window, and independent protection of
  existing services. An isolated synthetic observation cannot verify any
  of these. Stop if evidence is denied, unknown, stale or incomplete.
- [ ] **Separate recovery proof.** Review same-scope rollback, isolation and
  failure behavior; any real rehearsal must be explicitly approved and
  bounded. For stateful work independently approve backup provenance,
  restoration target, maximum recovery time and maximum data loss before
  a drill. Preserve Dify and AdGuard and existing data; do not make them
  live probe or failover targets. No authorization follows from this text.
- [ ] **Separate placement pilot and later rollout.** Only after evidence
  and recovery pass, approve the single workload, exact target/revision,
  duration, ownership, budget, stop/cleanup and receipt checks. Unknown cost
  or safety blocks placement. Any Docker/MCP connection or enablement,
  new access, spend, migration or deployment requires its own decision.
  Accept a pilot result separately; production placement or periodic review
  is not included and requires separate approval.

## Frontend acceptance
[DESIGN.md](DESIGN.md) governs Retro Tactile, warm surfaces/amber controls, compact data tables, keyboard palette, responsive and theme. Overview, Compute, Machines, Projects, Network, FinOps, Activity, Policies. Each route needs meaningful read-only state, evidence provenance, explicit unknown/blocked states, keyboard/focus and mobile handling; unsafe actions absent or disabled. Live status never implied by synthetic data.

## Reporting and change control
Use categorical evidence (planned / implemented offline / tested / live verified / accepted), not guessed percentage as release gate. No production cutover or policy weakening merely because tests pass. Record exact source SHA, CI links, blocked gates and next task. Keep older roadmap history at [pre-consolidation snapshot](https://github.com/kimdat546/infrastructure/blob/b458f2b61a0e6c3c4bf62c3572b3726b04ab2854/ROADMAP.md).

## Chưa làm

See [open work](PROJECT_STATE.md#chưa-làm) for Telegram, P7 backup and restore, Vercel and Docker costs, paused MCP and Docker work, and repository visibility.
