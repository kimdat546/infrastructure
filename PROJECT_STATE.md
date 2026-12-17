# Infrastructure — current state
**2026-12-18 ICT.** This is a current evidence summary, not a historical transcript. [Master roadmap](ROADMAP.md) defines acceptance; [handoff](SESSION_HANDOFF.md) defines next work. Detailed prior evidence: [immutable history](https://github.com/kimdat546/infrastructure/blob/b458f2b61a0e6c3c4bf62c3572b3726b04ab2854/PROJECT_STATE.md); [changelog](CHANGELOG.md).

## Verified development checkpoint
Rust FinOps full wire/CLI source retirement: 54 Rust tests and 28 complete report cases matched independent JS and injected transport; old Node test wrappers and oracle verified in CI 50138418896, two format hunks fixed before deletion. 31 legacy JS files remain; post-removal CI pending. Inventory Rust-only CI 50136583791 passed. No live HTTPS validation.
Inventory validator Rust CLI tested, 51 Rust tests and Python comparison green in [CI 50136075898](https://github.com/kimdat546/infrastructure/actions/runs/50136075898). Python source retired, post-removal CI pending.
Migration batch CI [50134168350](https://github.com/kimdat546/infrastructure/actions/runs/50134168350) on fd199789 passed 47 Rust, 7 TS integration/preview and 3 Chromium tests; all native/Wasm, formatting, lint and Svelte gates green. Replaced two CJS tests and the TSV converter; removed three accepted legacy sources. 41 legacy JS source files remain. Final deletion-tree [CI 50134635458](https://github.com/kimdat546/infrastructure/actions/runs/50134635458) passed all gates on 8b7db08.
Latest green source before documentation/migration update: c21b525857a0ae58d79d7db454f217dc0fc342db, [CI 50130079564](https://github.com/kimdat546/infrastructure/actions/runs/50130079564); screenshots checkpoint b458f2b61a0e6c3c4bf62c3572b3726b04ab2854. 46 Rust tests, 3 TypeScript gallery integration tests and 3 Chromium tests pass; native check, fmt, Clippy, core/JSON Wasm, locked dependencies and Svelte production build pass. Tested text/status contrast minima 5.49:1 light and 7.08:1 dark, not comprehensive WCAG. Two routes work with synthetic data; no live API/deployment. PR #1 remains draft, not merged; active branch verified at b458f2b61a0e6c3c4bf62c3572b3726b04ab2854 before this update. No active workflow files on that branch; historical one-shot CI branches exist.

| Area | Status | Next gate |
|---|---|---|
| GitHub | Connected; standard CI demonstrated | Real billing/quota evidence for private or potentially billable jobs; reusable bounded job path |
| Cloudflare | Inventory observed; partial billing | Validate usage response and scoped read-only Rust transport; independent invoice/quota evidence |
| Vercel | Inventory observed; billing unavailable | Read-only verified costs/usage and deployment inventory |
| Docker | Historical metadata/credit evidence; execution locked | Current eligible credit, account identity, inventory, TTL and durable receipts; paused |
| Private hosts/network | Dated inventory only | Verify safe read-only connectivity and capacity, no public admin exposure |
| Rust core | Native/Wasm tested | Complete wire/report parity, real transport and security; durable lifecycle integration |
| Rust CLI | Offline demo | Vetted read-only collect/validate commands and stable contracts |
| SvelteKit | Overview + FinOps synthetic | Other six screens, private API/auth, full accessibility |
| Deployment/observability | Design/limited historical provider reads | Authenticated staging, telemetry, health/rollback and retention |
| MCP | Paused, prior dev deployment exists | Do not reconnect or alter runtime unless concrete need and approved gates |

## Evidence and cost
Dated read-only [baseline report](reports/finops/2026-12-18-infrastructure-baseline.json) is the source for inventory and billing gaps. Do not treat historical screenshots or returned subscription prices as current quota or invoices. Latest recorded provider billing probes include GitHub 403, Cloudflare incomplete usage/403 and Vercel 404. Current invoice, cash spend, quota and Docker eligible credit remain unknown. Public standard CI compute expected zero; actual account bill not independently verified. No new private data in public preview. Git history exposure is not reversed by making repository private later.

## Open gates
- Complete Rust/TypeScript migration with independently captured parity fixtures, preserve behavior/safety and remove accepted legacy source; [migration plan](runbooks/RUST_MIGRATION.md).
- Frontend: six routes and mobile scroll affordance, comprehensive a11y and dependency audit.
- Live Rust HTTP/TLS/timeout/streaming validation and complete response/diagnostic parity; authenticated API, secret handling, account/window checks.
- Quota/spending, deployment, private-network and job authorization gates remain enforced; no execution permission from demo or passing tests.
- Public-repository history and previous token revocation review; no new private reports while public.
