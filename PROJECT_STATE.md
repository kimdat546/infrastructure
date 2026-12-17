# Infrastructure — current state
**2026-12-18 ICT.** This is a current evidence summary, not a historical transcript. [Master roadmap](ROADMAP.md) defines acceptance; [handoff](SESSION_HANDOFF.md) defines next work. Detailed prior evidence: [immutable history](https://github.com/kimdat546/infrastructure/blob/b458f2b61a0e6c3c4bf62c3572b3726b04ab2854/PROJECT_STATE.md); [changelog](CHANGELOG.md).

## Verified development checkpoint
Latest Docker validation: [CI 50140790334](https://github.com/kimdat546/infrastructure/actions/runs/50140790334) green on ef3a2b5, 55 Rust tests including 27 independent Docker wire cases. Frontend all eight routes implemented; [CI 50141230562](https://github.com/kimdat546/infrastructure/actions/runs/50141230562) on 1a723bb: all gates pass, including 4 Chromium tests. No live Docker auth/transport, digest or durable journal codec yet. 31 JS remain; no Python. No actual subagent execution.

Previous FinOps retirement: [CI 50138967428](https://github.com/kimdat546/infrastructure/actions/runs/50138967428) on 4d1ae5f37fe1e9e0687356e19127e78f026caedd. 54 Rust tests, 7 TS integration/preview and 3 Chromium tests, native/Wasm, fmt/Clippy, locked builds and source-retirement checks pass. Full FinOps report and CLI offline parity: 28 independent full cases (native Node verified in CI 50138418896), 16 projection cases, mock transport. Python inventory validator equivalent stdout and negative gates verified, retired in CI 50136583791. Thirteen of original 44 JS files retired; 31 remain (Docker 14, MCP 16, Docker generator 1); no tracked Python. No live Rust HTTPS, private API, or deploy. Prior two-route synthetic SvelteKit visual CI 50130079564; contrast minima 5.49:1 light / 7.08:1 dark on tested pairs, not full WCAG. Draft PR, no active workflow files on branch. Previous batch evidence in CHANGELOG and migration runbook.

| Area | Status | Next gate |
|---|---|---|
| GitHub | Connected; standard CI demonstrated | Real billing/quota evidence for private or potentially billable jobs; reusable bounded job path |
| Cloudflare | Inventory observed; partial billing | Validate usage response and scoped read-only Rust transport; independent invoice/quota evidence |
| Vercel | Inventory observed; billing unavailable | Read-only verified costs/usage and deployment inventory |
| Docker | Historical metadata/credit evidence; execution locked | Current eligible credit, account identity, inventory, TTL and durable receipts; paused |
| Private hosts/network | Dated inventory only | Verify safe read-only connectivity and capacity, no public admin exposure |
| Rust core | Native/Wasm tested | Docker/MCP parity, real transport and security; durable lifecycle integration |
| Rust CLI | Demo, inventory validator, explicit read-only FinOps collect (mock-tested) | Live read-only acceptance and transport security |
| SvelteKit | Eight synthetic read-only routes implemented | Private API/auth, real evidence views and full accessibility |
| Deployment/observability | Design/limited historical provider reads | Authenticated staging, telemetry, health/rollback and retention |
| MCP | Paused, prior dev deployment exists | Do not reconnect or alter runtime unless concrete need and approved gates |

## Evidence and cost
Dated read-only [baseline report](reports/finops/2026-12-18-infrastructure-baseline.json) is the source for inventory and billing gaps. Do not treat historical screenshots or returned subscription prices as current quota or invoices. Latest recorded provider billing probes include GitHub 403, Cloudflare incomplete usage/403 and Vercel 404. Current invoice, cash spend, quota and Docker eligible credit remain unknown. Public standard CI compute expected zero; actual account bill not independently verified. No new private data in public preview. Git history exposure is not reversed by making repository private later.

## Open gates
- Complete Rust/TypeScript migration with independently captured parity fixtures, preserve behavior/safety and remove accepted legacy source; [migration plan](runbooks/RUST_MIGRATION.md).
- Frontend: private API/auth, comprehensive visual/a11y and dependency audit. All eight routes implemented; mobile scroll hint added.
- Live Rust HTTP/TLS/timeout/streaming validation and expanded boundary/security parity; authenticated API, secret handling, account/window checks.
- Quota/spending, deployment, private-network and job authorization gates remain enforced; no execution permission from demo or passing tests.
- Public-repository history and previous token revocation review; no new private reports while public.
