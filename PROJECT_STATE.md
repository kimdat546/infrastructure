# Infrastructure — current state
**2026-12-18 ICT.** This is a current evidence summary, not a historical transcript. [Master roadmap](ROADMAP.md) defines acceptance; [handoff](SESSION_HANDOFF.md) defines next work. Detailed prior evidence: [immutable history](https://github.com/kimdat546/infrastructure/blob/b458f2b61a0e6c3c4bf62c3572b3726b04ab2854/PROJECT_STATE.md); [changelog](CHANGELOG.md).

## 2026-12-18 ICT — Private dashboard

[infra.hypercoding.dev](https://infra.hypercoding.dev) runs on Cloudflare Workers at [dc70e26](https://github.com/kimdat546/infrastructure/commit/dc70e2613ca0709c8a036943e8604f9ba5115521). Rust Wasm generates the read-only API. TypeScript handles HTTP, Web Crypto, one D1 read per authenticated dashboard API request and the private SvelteKit build. No VPS or Tunnel is required.

The owner confirmed sign-in on the original release. At the dashboard release, verified the exact hostname, single-owner OTP policy, 15-minute sessions, disabled workers.dev and previews, dedicated D1 binding, one active version at 100% and SHA-256 of all three modules. All 12 anonymous HTTPS probes redirected to Access. The login page returned 200. Authenticated browser checks used local signed fixtures.

One operator invocation collects scoped GitHub, Vercel and Cloudflare aggregates, validates them with Rust and the Wasm client preflight and can append one new D1 observation. A live validation and one insert with exact read-back succeeded. Refresh in the UI only reloads D1. The Worker has no provider API credentials. Stored observations are marked stale at 24 hours.

Overview, Compute and FinOps show the owner-reported Workers Free daily reference with 70%, 90% and 100% thresholds. A closed UTC window is marked separately. Daily estimates and the 7/30-day charts cannot establish remaining quota or authorize jobs. Billing, eligible credit and exact spend remain unknown.

Operator release [8fb20c6](https://github.com/kimdat546/infrastructure/commit/8fb20c647591d349268a4ca33f4db5db928f4570) adds a Node 24 option that verifies the deployed Rust Wasm SHA-256 before validation. A clean checkout with nine source files and no build artifacts validated live read-only aggregates from all three providers. Results matched the native Rust validator. The private receipt separately reports D1 rows read and written for the account and the dashboard database. These figures are not billed amounts. The dashboard and D1 schema are unchanged.

Passed strict operator compilation and 14 sync tests, including duplicate-window prevention in SQLite, wrong Wasm hash, UTC range, deployment drift and inconsistent D1 totals. No Worker release or CI run for this operator revision. See [release and recovery](runbooks/PRIVATE_DASHBOARD.md).

The owner approved a seven-day daily sync trial. The external task was created and read back as active with seven occurrences, pinned to the reviewed operator. Its first execution was still pending at setup. Allow at most one conditional D1 insert per window. Verify the receipt before reporting success. No backfill or automatic renewal. Keep execution of paid jobs, Docker, MCP and private machine connections paused.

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
