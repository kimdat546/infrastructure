# Infrastructure — master roadmap
**2026-12-19 ICT | Canonical scope, priority and acceptance gates.** See [PROJECT_STATE.md](PROJECT_STATE.md) for evidence and [SESSION_HANDOFF.md](SESSION_HANDOFF.md) for next actions.

> **2026-12-19 · Automation policy.** Every "Separate … approval" list below (M2–M6 and linked runbooks) is superseded by [AGENTS.md › Chính sách tự động](AGENTS.md#chính-sách-tự-động-owner-2026-12-19): the agent proceeds and logs, asking first only for real spend/plan upgrade/over-free-tier use, data deletion, internet exposure, new secrets/accounts, or merges to `main`. The lists remain as technical checklists. `billing-read-once.yml` was removed from the tree (evidence of run 50371587506 stays in git history); `ci.yml` runs secret-free PR checks.

## Mission
Personal Infrastructure Control Center for the owner and AI coding agents: discover and monitor existing resources; choose safe, cost-effective compute; build, test, deploy, verify and recover projects; preserve technical context across sessions. Target USD 0 incremental cash spend, never infer actual zero from missing data. Reuse available tools first. Rust-first and TypeScript are required architecture, not substitutes for a working product.

## Product boundaries
Cloudflare-first where compatible, GitHub source/CI, optional Vercel, private machines and Coolify for suitable persistent workloads; private network stays private. Dashboard is presentation only. Rust owns backend, provider adapters, policies, orchestration, CLI, native agents and tooling. SvelteKit + TypeScript owns FE; no hand-authored legacy JavaScript in the final maintained source tree. Shell/YAML/JSON/Markdown remain declarative or thin glue; generated JS and dependency internals are not legacy source. No credentials/private observations in public builds. No production change or new potentially billable jobs without required authorization/evidence.

## Original phases (not strict sequential dependencies)
| ID | Outcome | Current evidence | Completion gate |
|---|---|---|---|
| P1 | Foundation | Implemented; repository temporarily public | Versioned inventory/policies, current runbooks, reproducible validation, reviewed Git history/access, return to private when owner directs |
| P2 | FinOps & inventory | Partial, single-run sync, Workers history and daily thresholds | Authenticated read-only evidence with source/time/units/reset; missing values explicit; quota/credit/budget verified before billable actions; GitHub/Cloudflare/Vercel/Docker gaps accounted for |
| P3 | Compute | Partial; bounded standard GitHub CI proven, other execution locked | Scoped reviewed job, dispatch/result/cancel/timeout, durable journal and ownership, quota/cost gates, no unsafe retry, terminal cleanup evidence |
| P4 | Private machines/network | Ingress live, host recovery tested offline | Version and connectivity verified; least-privilege allowlist and negative tests; read-only telemetry; no public admin ports; explicit approval for agent installation |
| P5 | Dashboard/observability | 8/8 private routes deployed behind Access with dated counts | Eight usable read-only screens, authenticated data path, dated/unknown/stale/error states, accessible light/dark/mobile, bounded logs/retention and alerts |
| P6 | Deployment | Dashboard published manually, general automation pending | Isolated staging build/test from immutable revision, health check, rollback and evidence; production approval separately |
| P7 | Optimization | Policy design only | Measured workload placement with capacity, credits and failure bounds; restore drill; approved periodic reviews |

## ThinkPad delivery priority

Agent audit and automatic updates precede permanent installation. [Pilot acceptance](runbooks/THINKPAD_PILOT.md) requires a local sample, live intake, owner-only audit, one signed delivery and verified recovery on ThinkPad before considering VPS. Multi-AI management remains deferred.

## Delivery order (owner's current product direction)
| Milestone | Deliverable | Exit evidence |
|---|---|---|
| M1 | Read-only dashboard and migration foundation | Eight routes with honest synthetic/unknown data; reusable tables, controls and contract; frontend/browser checks; incremental Rust/TS replacement of legacy modules |
| M2 | Private authenticated MVP | Real read-only inventory and FinOps from reviewed Rust adapters, versioned API, explicitly approved direct private release with post-checks and rollback, auth/deny tests, no leaked data, safe unknown states; security and dependency review. See the [M2 acceptance checklist](#m2-acceptance-checklist) |
| M3 | Development orchestration | Bounded GitHub job dispatch with reviewed scope, logs, terminal result, durable state and policy enforcement; no general-purpose remote shell. See the [M3 acceptance checklist](#m3-acceptance-checklist) |
| M4 | Private machines/network | Least-privilege read-only evidence, scoped capacity and service health; protect Dify and AdGuard. See the [M4 acceptance checklist](#m4-acceptance-checklist) |
| M5 | Deployment automation | Approved staging/rollback/health check; production separately authorized. See the [M5 acceptance checklist](#m5-acceptance-checklist) |
| M6 | Resource optimization | Evidence-based workload placement and credit accounting; Docker/MCP only when useful and gates pass. See the [M6 acceptance checklist](#m6-acceptance-checklist) |

M1 source migration milestone accepted offline: 44/44 JS removed, zero tracked legacy JS/Python; [CI 50151632442](https://github.com/kimdat546/infrastructure/actions/runs/50151632442) on daf782a3e9427074f72477bfcf976a9b7e7ef4c2. Eight synthetic UI routes tested. M2 private authenticated read-only MVP is now the immediate focus; owner login confirmed, with provider refresh and FinOps work in progress. Preserve immutable history and fixtures, and keep source guard enabled. See [Rust migration](runbooks/RUST_MIGRATION.md). MCP development/runtime changes and Docker execution remain paused; offline migration/retirement planning may proceed without reviving them. No new broad tooling project merely to remove a language.

## M2 acceptance checklist

**2026-12-19 ICT · Offline evidence recorded; M2 is not yet accepted live.**
The [PR #3 source](https://github.com/kimdat546/infrastructure/pull/3) at
[1aa7c5f](https://github.com/kimdat546/infrastructure/commit/1aa7c5f75225188536d7e08c9a403ba3db741ed2)
is the owner-accepted offline evidence baseline, not a production-ready Billing
candidate. The owner reported Mac `validate_edge.sh` exit 0 after the defensive
review (signed native origin and browser denial, private Playwright 5/5, eight
default Worker routes, Rust-to-FinOps browser smoke and sync **tests** 15/15);
runner checks and Rust formatting passed. The release entry still has no
runtime source for GitHub monthly billing. No live Billing evidence follows.

**Owner decision, 2026-12-19 ICT:** remove the separate Private staging gate
for M2 only. The owner accepts a direct release to the existing owner-only
dashboard after preflight and explicit approval, with immediate checks and a
verified rollback ready. This does not change the staging policy for other
releases or authorize a Billing read, Billing activation, or deployment.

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
- [ ] **Direct private release acceptance and recovery.** Pin and verify the
  exact candidate and three release modules; resolve dependency/security and
  compatibility findings and establish the known-good inventory-only Worker
  version before approval. After an approved release, verify owner-only Access,
  no-store, legacy v6 compatibility and evidence clearing on denial. Roll back
  on failure. An inventory-only release does not close the real Billing gate.
  Follow the [direct release handoff](https://github.com/kimdat546/infrastructure/blob/1299c4bf3368dbb12d47526db81ac728de37d5d2/SESSION_HANDOFF.md#m2-direct-private-release-plan-not-executed).

### M2 technical checklist (formerly separate approval gates)

1. **Real Billing read (blocked; original approval consumed).** The owner
   already used the single approved personal summary GET via the
   [branch-only Actions check](runbooks/GITHUB_BILLING_BRANCH_CHECK.md).
   Keep `ops/billing-read-once` as-is. Its workflow file is no longer on
   review branches (removed 2026-12-19); do not recreate it, retry the
   request, or access the secret. A future
   read would require owner remediation and fresh approval for the exact
   reviewed revision, personal scope, UTC month and expected zero incremental
   spend. Preserve one summary GET, 10 seconds, 1 MiB, no retries, and
   sanitized status only. There is no authorization to activate a runtime
   Billing source, merge to the default branch or deploy.
2. **Direct private deployment and recovery.** Obtain explicit approval for
   the immutable candidate, artifact digests, existing private target,
   permitted runtime source (if any), expected cost, checks and stop/rollback
   triggers. A local smoke or successful Billing read is not approval.
   Preserve owner-only Access, inventory v6 and the existing data stores.
   On failed access, no-store, v6, evidence clearing or target/binding checks,
   restore the verified inventory-only Worker Version ID and repeat checks.
   No changes to DNS, Access, D1, other services or scheduled jobs; retain the
   approved Wasm digest while the separate trial may still be active.

This checklist does not authorize touching the existing seven-day trial:
no rerun, receipt check for this work, backfill, extension or replacement.

## M3 acceptance checklist

**2026-12-19 ICT · Offline evidence recorded; live M3 remains open.**
The owner reports that PR #3
[`f816e69`](https://github.com/kimdat546/infrastructure/commit/f816e699ac8aadbad85bfa0d5babd1f36d10b0d5)
passed on Mac: infra-core 50/50, infra-finops-json 52/52 (including
job_review_cli), `jobs reconcile --fixture`, inventory validation and Rust
formatting. This is the source and evidence baseline for review, not an
approved live candidate. The owner later reported the M3 checklist applied
cleanly and inventory validation passed at PR #3 `a32edbc`. Earlier
standard CI does not demonstrate M3's authority, controls or lifecycle.

- [x] **Bounded review, offline.** The [job review fixture](runbooks/M3_JOB_REVIEW.md)
  pins the owner, repository, workflow, commit and timeout, and rejects
  missing, stale, mismatched or ambiguous synthetic history and quota
  evidence. Its review result is not permission or a reservation.
- [x] **Scoped receipts, offline.** The
  [receipt fixture](runbooks/GITHUB_JOB_EVIDENCE.md) checks the reviewed run,
  attempt and required jobs. Partial, wrong-scope or contradictory evidence
  cannot yield terminal success. An empty set is not success.
- [x] **Reconciliation, offline.** The
  [two-snapshot fixture](runbooks/GITHUB_JOB_EVIDENCE.md#compare-two-snapshots-offline-fixture)
  withholds out-of-order or regressive results. A prior success never
  substitutes for an Unknown or Rejected latest result. All fixture CLI
  outputs keep execution disabled.
- [ ] **Real identity, provenance and authorization.** Independently verify
  the owner, account, repository, allowed ref, exact source commit and
  workflow digest, run attempt and expected job set. Review trusted workflow
  inputs, least-privilege access and fail-closed denial of untrusted or
  mismatched inputs. Caller-supplied assertions and fixture results are not
  verified observations.
- [ ] **Current quota, enforceable cost and durable ownership.** Verify
  account-specific included runner allowance and enforceable protection from
  paid overage for the exact workload and time window. Unknown or stale
  evidence blocks. Before any submission, require durable intent and
  reservation, exclusive ownership and replay protection that survive restart,
  concurrent attempts and ambiguous responses. Include all relevant revisions
  and attempts in the ownership check. Loss of a receipt or lease must not
  cause another dispatch, automatic re-arming, adoption by name or release
  of an unresolved reservation.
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

### M3 technical checklist (formerly separate owner approvals)

1. **Review one immutable candidate before any live integration or read.**
   Privately record the exact real account and resources, allowed ref, full
   source SHA, workflow digest, fixed non-production build/test scope, and
   intended permissions, time and cost limits. Use only the standard
   GitHub-hosted Linux runner profile under the no-incremental-cash target;
   no fallback to another account, larger runner, private host or remote
   shell. The repository is public; report only sanitized public-safe
   categories, not private identities, quota records, raw logs or secrets.
   Get distinct owner approval for read-only live preflight or connection,
   and for any new access, secret handling, resource or configuration
   change. Never read/export secret values for verification.
2. **Approve the exact run only after preflight and candidate review.** A
   future pilot is at most one explicitly owner-approved bounded job. Scope
   its durable single-use authorization to the approved account, workflow,
   ref and SHA. Pin expiry, concurrency, evidence and the stop/recovery plan.
   Provider concurrency is not a lifetime lock. Confirm ownership,
   fresh included quota and enforced cost controls again at launch; stop
   on drift or unknown or unavailable controls. No authorization for
   reruns, automatic retries, recurring schedules, general automation,
   artifact publication or deployment.
3. **Close the pilot and record evidence; accept separately.** On denial,
   scope or budget drift, timeout, lost ownership or ambiguous outcome, block
   new work. After success or failure, verify that the temporary M3 capability
   is disabled or expired, without changing other workflows. Deactivation
   is not cancellation. Cancel only an exact verified owned run and only
   within the separately approved recovery scope. Keep sanitized audit
   evidence and any unresolved reservation until authorized reconciliation
   finds an authenticated terminal outcome or independently confirms
   absence, with cleanup and usage reconciled. A cancellation request,
   timeout or missing receipt is not confirmation. Keep execution disabled
   if recovery cannot be verified. Any wider rollout or deployment needs its
   own approval after the lifecycle and recovery gates pass.

This checklist does not reopen M2 Billing, change the M2 direct private release
or approval rules, touch `ops/billing-read-once`, or alter the separate
seven-day trial. No provider connection, credential change, dispatch,
deployment, schedule change or spend is authorized by this text.

## M4 acceptance checklist

**2026-12-19 ICT · Offline accepted; live M4 remains open.** The owner
reports PR #3 [`bb2d9a8`](https://github.com/kimdat546/infrastructure/commit/bb2d9a84109adfa9c8ca18183608021c2f72059a) applied cleanly and passed on Mac:
infra-core 57/57, infra-finops-json 54/54 (including `private_health_cli`),
`machines health --fixture`, inventory validation and Rust formatting.
See the [fixture and trust model](runbooks/M4_PRIVATE_READ_ONLY.md).
Historical telemetry evidence does not authorize this milestone's live work.

- [x] **Reviewable least-privilege model.** Bind each synthetic evidence slot
  to its own expected source and subject. Model a bounded read-only capacity
  and service projection, not a connection, grant, discovery or control.
- [x] **Scoped fixture acceptance.** The offline evaluator and CLI cover
  fresh in-scope evidence, measured zero vs missing, independent
  Dify/AdGuard health, unavailable vs unhealthy, and rejection of malformed,
  duplicate, mismatched, stale or future evidence. Missing and denied remain
  Unknown. The fixture does not prove authenticated live provenance, machine
  reachability, capacity, service health or recovery.
- [ ] **Non-disruptive live evidence.** Obtain approval for one exact
  owner-approved machine, existing read-only evidence source, fields, recipient,
  time and cost bound. Demonstrate provenance, scope, freshness, safe denial
  and expiry without accessing other machines or contacting Dify or AdGuard.
- [ ] **Production acceptance and recovery.** After reviewed pilot evidence,
  separately approve the exact immutable candidate and rollout/rollback.
  Verify least privilege, security, evidence retention and controlled
  withdrawal first. No production release follows from a passing pilot.

### M4 technical checklist (formerly separate approvals)

One read on an existing authorized evidence path is not authority to create
accounts, read or change credentials, open routes, alter Tailscale/firewall
or other access, install an agent, deploy or spend. Each needed change must
be scoped and approved separately. If the approved path is unavailable or
uncertain, stop at Unknown without probing or expanding access. The
[runbook](runbooks/M4_PRIVATE_READ_ONLY.md#later-approval-gates-not-authorization)
defines the evidence, limits and acceptance record for a future review.

M2 Billing and release gates, M3 execution gates and the seven-day trial
remain unchanged.

## M5 acceptance checklist

**2026-12-19 ICT · Offline accepted; automation remains disabled.** The owner
reports the M5 post-check patch applied cleanly and was pushed to PR #3 at
[`75b4219`](https://github.com/kimdat546/infrastructure/commit/75b4219c27bf473634d68b01cbbf0b15427f9ddc). Mac PASS: infra-core 67/67, infra-finops-json 58/58
(including `release_postcheck_cli`), `releases postcheck --fixture`,
inventory validation and Rust formatting. These results close the offline
fixture checkpoint, not real staging, recovery or production acceptance.

- [x] **Artifact consistency, offline.** The
  [release-review fixture](runbooks/M5_RELEASE_EVIDENCE.md) compares exact
  candidate and rollback scope, source, version label, module roles and
  digests. Changed bytes, missing evidence or a wrong target block the
  comparison; fixture labels do not identify a real platform version.
- [x] **Post-check and reversion evidence, offline.** The
  [post-check fixture](runbooks/M5_RELEASE_EVIDENCE.md#compare-post-check-and-reversion-evidence-offline-fixture)
  checks separately pinned, timely candidate and known-good receipts.
  A matching reversion cannot erase candidate failure; missing or
  mismatched evidence remains unconfirmed. The owner-reported CLI and
  process suite passed. No provider provenance, real health or rollback
  execution is established by either fixture.
- [ ] **Independently approved staging and actual post-checks.** Pin the
  immutable candidate source, approved artifact digests, account/target and
  expected platform version. Review permissions, isolation, retention,
  expected zero incremental cash cost and bounds before approval. Verify
  real health, authenticated owner read, non-owner denial without protected
  data and private no-store behavior on the approved staging target.
- [ ] **Independently approved recovery and evidence.** Pin an independently
  verified known-good platform version and its artifacts/scope; a Git SHA is
  not the version to restore. After separately approving a bounded staging
  recovery exercise, prove which exact candidate was superseded and retest
  health, authorized access, denial and no-store for the restored version.
  Require backup and restoration evidence for stateful changes. Missing or
  uncertain proof blocks acceptance; do not guess or retry automatically.
- [ ] **Separate production and recovery authority.** After staging and
  recovery are accepted, approve the exact production target, immutable
  artifacts, post-checks, stop criteria, budget and explicitly bounded
  recovery actions. A fixture match, successful staging check or recovery
  drill is not authorization to release or roll back production.

The M2 direct-release exception applies only to M2; M5 still requires
isolated staging. Any new credentials, access/resource changes or spending
are separate decisions. See the [remaining acceptance
gates](runbooks/M5_RELEASE_EVIDENCE.md#remaining-acceptance-not-authorization).
M2/M3/M4 live gates, the ops branch and the seven-day trial are unchanged.

## M6 acceptance checklist

**2026-12-19 ICT · Offline accepted; measured live optimization is open.**
The owner reported clean apply and Mac PASS at [PR #3](https://github.com/kimdat546/infrastructure/pull/3)
[`65fd722`](https://github.com/kimdat546/infrastructure/commit/65fd722298c9f186b7a6bbf93a389710f0e71187): infra-core 72/72, infra-finops-json 60/60 (including
`placement_evidence_cli`), `placement review --fixture`, inventory
validation and Rust formatting.

- [x] **Scoped placement evidence, offline.** The
  [fixture](runbooks/M6_PLACEMENT_EVIDENCE.md) compares one fixed proposal
  and target. Fresh matched evidence must cover measured memory and
  scratch reserves, whole-window zero cash and eligible credit, separate
  protection of Dify and AdGuard, and rollback evidence. A stateful
  profile also requires backup and restore evidence within independently
  pinned time and data-loss limits. Missing, stale, wrong-scope or
  insufficient evidence holds; a complete fixture proves no real values
  and does not select or move a workload.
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

No real capacity, provider balance, placement, restore or rollout was
verified. The [runbook](runbooks/M6_PLACEMENT_EVIDENCE.md#separate-approval-gates-not-authorization)
defines the evidence and stop rules. M2–M5 gates, the ops branch and the
separate seven-day trial are unchanged.

## Frontend acceptance
[DESIGN.md](DESIGN.md) governs Retro Tactile, warm surfaces/amber controls, compact data tables, keyboard palette, responsive and theme. Overview, Compute, Machines, Projects, Network, FinOps, Activity, Policies. Each route needs meaningful read-only state, evidence provenance, explicit unknown/blocked states, keyboard/focus and mobile handling; unsafe actions absent or disabled. Live status never implied by synthetic data.

## Reporting and change control
Use categorical evidence (planned / implemented offline / tested / live verified / accepted), not guessed percentage as release gate. Prior 37% project and 65% Rust estimates are informal, not measured. No production cutover or policy weakening merely because tests pass. Record exact source SHA, CI links, blocked gates and next task. Keep older roadmap history at [pre-consolidation snapshot](https://github.com/kimdat546/infrastructure/blob/b458f2b61a0e6c3c4bf62c3572b3726b04ab2854/ROADMAP.md).

## M2 dashboard and M4 monitoring checkpoint on 2026-12-18

[infra.hypercoding.dev](https://infra.hypercoding.dev) runs the private dashboard from [b796167](https://github.com/kimdat546/infrastructure/commit/b796167b1f632718b09186ca26b09b922737adfe) at 100% traffic. The existing Rust Wasm v6 API is byte-identical. The TypeScript bridge serves four additional owner-only GET paths. All three downloaded module hashes matched and all 16 anonymous HTTPS checks redirected to Access. The email form returned 200. Owner sign-in was confirmed on the original release. Authenticated tests for this revision used local signed fixtures.

[Machines](https://infra.hypercoding.dev/machines/) previews local agent JSON in memory. The Rust binary supports bounded CPU, memory, disk, network and uptime samples. The static Linux x86-64 package ran in an isolated Linux environment. macOS parsing has fixture coverage only. A disposable Rust signature passed through the separate receiver to local D1. No device was connected or installed. Dedicated ingress and D1 are live with no device keys or release offer. See [machine telemetry](runbooks/MACHINE_TELEMETRY.md).

[Activity](https://infra.hypercoding.dev/activity/) shows up to 20 agent events including issues and eight separate provider observations. Only successful provider writes appear in the latter. [FinOps](https://infra.hypercoding.dev/finops/) adds a fixed snapshot of D1 row counts and R2 operations across seven full UTC days. The private STORAGE binding is separate from the trial and must be refreshed independently. No monetary values or quota balances are inferred. Keep private observations outside Git.

The approved external trial is limited to seven daily slots, pinned to [8fb20c6](https://github.com/kimdat546/infrastructure/commit/8fb20c647591d349268a4ca33f4db5db928f4570). After release the pinned operator validated the live Rust module and provider aggregates in read-only mode. The first-write status recorded at that earlier checkpoint is historical; the M2 acceptance checklist does not require rechecking or changing that trial.

Use the M2 approval gates above for billing. Before any separately authorized remote enrollment, confirm approved private access to a pilot host, validate counters there and review separate ingress and key provisioning. Keep Docker and MCP execution paused. No paid resources or general job dispatch. Target USD 0 incremental spend.

See the [release runbook](runbooks/PRIVATE_DASHBOARD.md).
