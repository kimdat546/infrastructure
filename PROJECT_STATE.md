# Infrastructure — current state
**2026-12-18 ICT.** This is a current evidence summary, not a historical transcript. [Master roadmap](ROADMAP.md) defines acceptance; [handoff](SESSION_HANDOFF.md) defines next work. Detailed prior evidence: [immutable history](https://github.com/kimdat546/infrastructure/blob/b458f2b61a0e6c3c4bf62c3572b3726b04ab2854/PROJECT_STATE.md); [changelog](CHANGELOG.md).

## Verified development checkpoint
Private static origin [fc79176](https://github.com/kimdat546/infrastructure/commit/fc79176aa5c49e088a0d3ac6726818dba6cd6971) passed local testing on 2026-12-18 ICT. The signed integration test used a temporary RSA key and a simulated Access edge with the real loopback Rust binary. All eight pages, 24 assets and both endpoints passed. Navigation, mobile reload, CSS policy, authorization loss and HTTP denial checks passed. See the [reproduction steps](runbooks/PRIVATE_STATIC_ACCEPTANCE.md).

Local Rust 1.100.1, Node 24.24.0 and Chromium 158.0.8127.0. Passed 87 Rust tests, fmt, Clippy, core/JSON Wasm, inventory validation, zero tracked legacy JS/Python, 7 TypeScript tests, Svelte check with no warnings or errors, both builds, 4 demo and 2 mocked private browser tests plus the signed loopback checks. The Playwright browser CDN returned 403, so the isolated test used Chromium 158 from @sparticuz/chromium 158.0.1 outside the project. No changes to project dependencies. No new GitHub Actions run.

Read-only Cloudflare preflight on 2026-12-18 found the active zone, wildcard A, an OTP identity provider, no matching dedicated DNS, Worker route/custom domain or Access application and zero active or inactive non-deleted tunnels. The wildcard may resolve the hostname elsewhere. No DNS, Access, Tunnel, Worker or production changes. Infrastructure MCP status returned read-only with execution disabled and credit unknown.

Next, implement bounded TLS refresh of the public signing keys from the configured issuer with expiry and rotation tests. Review Access claims, dependencies and origin security, verify private host capacity, then stage owner-only OTP Access for 15 minutes before dedicated Tunnel and exact DNS. Test genuine OTP, signed HTTPS and rollback. Connect reviewed read-only inventory and FinOps evidence. Keep jobs blocked and invoice unknown.

Private API + FE candidate accepted offline: [CI 50209325931](https://github.com/kimdat546/infrastructure/actions/runs/50209325931) on eb30416ca38b159d852edebcee2e72c70d8557fd, 80 Rust / 7 TS / 6 Chromium tests. Dedicated infra.hypercoding.dev planned; not deployed. See runbooks/PRIVATE_DASHBOARD.md.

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
| SvelteKit | Eight demo and eight signed private routes tested locally | Real Access login, real evidence views and full accessibility |
| Deployment/observability | Private origin tested on loopback | Authenticated staging, telemetry, health/rollback and retention |
| MCP | Status verified read-only, execution off | Do not reconnect or alter runtime unless concrete need and approved gates |

## Evidence and cost
Dated read-only [baseline report](reports/finops/2026-12-18-infrastructure-baseline.json) is the source for inventory and billing gaps. Do not treat historical screenshots or returned subscription prices as current quota or invoices. Latest recorded provider billing probes include GitHub 403, Cloudflare incomplete usage/403 and Vercel 404. Current invoice, cash spend, quota and Docker eligible credit remain unknown. Public standard CI compute expected zero; actual account bill not independently verified. No new private data in public preview. Git history exposure is not reversed by making repository private later.

## Open gates
- Maintain zero legacy JS/Python and independent parity fixtures; runtime/security acceptance separate; [migration plan](runbooks/RUST_MIGRATION.md).
- Frontend: live Access acceptance, comprehensive visual/a11y and dependency audit. All eight routes implemented; mobile scroll hint added.
- Live Rust HTTP/TLS/timeout/streaming validation and expanded boundary/security parity; authenticated API, secret handling, account/window checks.
- Quota/spending, deployment, private-network and job authorization gates remain enforced; no execution permission from demo or passing tests.
- Public-repository history and previous token revocation review; no new private reports while public.
