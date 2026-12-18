# Infrastructure — master roadmap
**2026-12-18 ICT | Canonical scope, priority and acceptance gates.** See [PROJECT_STATE.md](PROJECT_STATE.md) for evidence and [SESSION_HANDOFF.md](SESSION_HANDOFF.md) for next actions.

## Mission
Personal Infrastructure Control Center for the owner and AI coding agents: discover and monitor existing resources; choose safe, cost-effective compute; build, test, deploy, verify and recover projects; preserve technical context across sessions. Target USD 0 incremental cash spend, never infer actual zero from missing data. Reuse available tools first. Rust-first and TypeScript are required architecture, not substitutes for a working product.

## Product boundaries
Cloudflare-first where compatible, GitHub source/CI, optional Vercel, private machines and Coolify for suitable persistent workloads; private network stays private. Dashboard is presentation only. Rust owns backend, provider adapters, policies, orchestration, CLI, native agents and tooling. SvelteKit + TypeScript owns FE; no hand-authored legacy JavaScript in the final maintained source tree. Shell/YAML/JSON/Markdown remain declarative or thin glue; generated JS and dependency internals are not legacy source. No credentials/private observations in public builds. No production change or new potentially billable jobs without required authorization/evidence.

## Original phases (not strict sequential dependencies)
| ID | Outcome | Current evidence | Completion gate |
|---|---|---|---|
| P1 | Foundation | Implemented; repository temporarily public | Versioned inventory/policies, current runbooks, reproducible validation, reviewed Git history/access, return to private when owner directs |
| P2 | FinOps & inventory | Partial, D1 provider snapshots and Workers history | Authenticated read-only evidence with source/time/units/reset; missing values explicit; quota/credit/budget verified before billable actions; GitHub/Cloudflare/Vercel/Docker gaps accounted for |
| P3 | Compute | Partial; bounded standard GitHub CI proven, other execution locked | Scoped reviewed job, dispatch/result/cancel/timeout, durable journal and ownership, quota/cost gates, no unsafe retry, terminal cleanup evidence |
| P4 | Private machines/network | Inventory/design only | Version and connectivity verified; least-privilege allowlist and negative tests; read-only telemetry; no public admin ports; explicit approval for agent installation |
| P5 | Dashboard/observability | 8/8 private routes deployed behind Access with dated counts | Eight usable read-only screens, authenticated data path, dated/unknown/stale/error states, accessible light/dark/mobile, bounded logs/retention and alerts |
| P6 | Deployment | Dashboard published manually, general automation pending | Isolated staging build/test from immutable revision, health check, rollback and evidence; production approval separately |
| P7 | Optimization | Policy design only | Measured workload placement with capacity, credits and failure bounds; restore drill; approved periodic reviews |

## Delivery order (owner's current product direction)
| Milestone | Deliverable | Exit evidence |
|---|---|---|
| M1 | Read-only dashboard and migration foundation | Eight routes with honest synthetic/unknown data; reusable tables, controls and contract; frontend/browser checks; incremental Rust/TS replacement of legacy modules |
| M2 | Private authenticated MVP | Real read-only inventory and FinOps from reviewed Rust adapters, versioned API, private staging, auth/deny tests, no leaked data, safe unknown states; security and dependency review |
| M3 | Development orchestration | Bounded GitHub job dispatch with reviewed scope, logs, terminal result, durable state and policy enforcement; no general-purpose remote shell |
| M4 | Private machines/network | Least-privilege read-only connection, capacity and service health; protect existing services |
| M5 | Deployment automation | Approved staging/rollback/health check; production separately authorized |
| M6 | Resource optimization | Evidence-based workload placement and credit accounting; Docker/MCP only when useful and gates pass |

M1 source migration milestone accepted offline: 44/44 JS removed, zero tracked legacy JS/Python; [CI 50151632442](https://github.com/kimdat546/infrastructure/actions/runs/50151632442) on daf782a3e9427074f72477bfcf976a9b7e7ef4c2. Eight synthetic UI routes tested. M2 private authenticated read-only MVP is now the immediate focus; owner login confirmed, with provider refresh and FinOps work in progress. Preserve immutable history and fixtures, and keep source guard enabled. See [Rust migration](runbooks/RUST_MIGRATION.md). MCP development/runtime changes and Docker execution remain paused; offline migration/retirement planning may proceed without reviving them. No new broad tooling project merely to remove a language.

## Frontend acceptance
[DESIGN.md](DESIGN.md) governs Retro Tactile, warm surfaces/amber controls, compact data tables, keyboard palette, responsive and theme. Overview, Compute, Machines, Projects, Network, FinOps, Activity, Policies. Each route needs meaningful read-only state, evidence provenance, explicit unknown/blocked states, keyboard/focus and mobile handling; unsafe actions absent or disabled. Live status never implied by synthetic data.

## Reporting and change control
Use categorical evidence (planned / implemented offline / tested / live verified / accepted), not guessed percentage as release gate. Prior 37% project and 65% Rust estimates are informal, not measured. No production cutover or policy weakening merely because tests pass. Record exact source SHA, CI links, blocked gates and next task. Keep older roadmap history at [pre-consolidation snapshot](https://github.com/kimdat546/infrastructure/blob/b458f2b61a0e6c3c4bf62c3572b3726b04ab2854/ROADMAP.md).

## M2 checkpoint on 2026-12-18

[infra.hypercoding.dev](https://infra.hypercoding.dev) runs on Cloudflare Workers at [bfc7f40](https://github.com/kimdat546/infrastructure/commit/bfc7f402e1bc0a2ed0dd1526396ec858ef9ebbfe). Rust Wasm generates the read-only API. TypeScript handles HTTP, Web Crypto, one D1 read per authenticated dashboard API request and the private SvelteKit build. No VPS or Tunnel is required.

Overview, Compute and FinOps chart 7 or 30 complete UTC days of account Workers estimates, with week-over-week comparison, metric selector and daily table. The current partial day remains separate. A dedicated D1 database holds private aggregate observations. The Rust adapter validates the provider snapshot and daily GraphQL rows. The first observation was inserted and read back exactly. Refresh reloads the latest stored observation without redeploying. No background sync. Stale after 24 hours. Actual spend, quota and eligible credit remain unknown.

Next for M2, automate the collection step with scoped read-only credentials only after access and cost checks. Verify account, billing period and quota before reporting amounts or enabling alerts. Complete access-denial and accessibility reviews. Keep scheduled jobs, private machines, Docker and MCP execution paused. Target USD 0 incremental spend.

See the [release runbook](runbooks/PRIVATE_DASHBOARD.md).
