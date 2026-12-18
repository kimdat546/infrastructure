# Infrastructure — master roadmap
**2026-12-19 ICT | Canonical scope, priority and acceptance gates.** See [PROJECT_STATE.md](PROJECT_STATE.md) for evidence and [SESSION_HANDOFF.md](SESSION_HANDOFF.md) for next actions.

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
| M3 | Development orchestration | Bounded GitHub job dispatch with reviewed scope, logs, terminal result, durable state and policy enforcement; no general-purpose remote shell |
| M4 | Private machines/network | Least-privilege read-only connection, capacity and service health; protect existing services |
| M5 | Deployment automation | Approved staging/rollback/health check; production separately authorized |
| M6 | Resource optimization | Evidence-based workload placement and credit accounting; Docker/MCP only when useful and gates pass |

M1 source migration milestone accepted offline: 44/44 JS removed, zero tracked legacy JS/Python; [CI 50151632442](https://github.com/kimdat546/infrastructure/actions/runs/50151632442) on daf782a3e9427074f72477bfcf976a9b7e7ef4c2. Eight synthetic UI routes tested. M2 private authenticated read-only MVP is now the immediate focus; owner login confirmed, with provider refresh and FinOps work in progress. Preserve immutable history and fixtures, and keep source guard enabled. See [Rust migration](runbooks/RUST_MIGRATION.md). MCP development/runtime changes and Docker execution remain paused; offline migration/retirement planning may proceed without reviving them. No new broad tooling project merely to remove a language.

M3 offline preparation now covers the [job review fixture](runbooks/M3_JOB_REVIEW.md)
and [strict receipt fixture](runbooks/GITHUB_JOB_EVIDENCE.md), including
[two-snapshot comparison](runbooks/GITHUB_JOB_EVIDENCE.md#compare-two-snapshots-offline-fixture)
with historical evidence separated from the latest result. They are not
evidence of live execution, provider authenticity, durable state or budget
enforcement. M3 remains open.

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
  Follow the [direct release handoff](SESSION_HANDOFF.md#m2-direct-private-release-plan-not-executed).

### Separate approval gates (not authorization)

1. **Real Billing read (blocked; original approval consumed).** The owner
   already used the single approved personal summary GET via the
   [branch-only Actions check](runbooks/GITHUB_BILLING_BRANCH_CHECK.md).
   Keep `ops/billing-read-once` as-is, overriding the older runbook cleanup
   step for this run. Do not update, delete or recreate the branch, dispatch
   or re-run the workflow, retry the request, or access the secret. A future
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
