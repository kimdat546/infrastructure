# Infrastructure — current state
**2026-12-18 ICT.** This is a current evidence summary, not a historical transcript. [Master roadmap](ROADMAP.md) defines acceptance; [handoff](SESSION_HANDOFF.md) defines next work. Detailed prior evidence: [immutable history](https://github.com/kimdat546/infrastructure/blob/b458f2b61a0e6c3c4bf62c3572b3726b04ab2854/PROJECT_STATE.md); [changelog](CHANGELOG.md).

## FinOps monthly summary · offline development
The review-only patch based on `535d86f` adds scoped personal calendar-month evidence without changing the v1 detail totals or preview diagnostics. The private dashboard can display the optional projection and declines wrong-account, wrong-month and expired-session evidence. The deployed bridge remains unchanged and does not supply this projection. Currency, quotas and invoices are not inferred.
Verified locally: synthetic decimal arithmetic, unchanged frozen v1 wire fixtures, 8 Node decoder tests, clean diff. On the owner's Mac, the original patch passed all 12 adapter cases and the
synthetic CLI; the full crate run flagged the pre-existing release workflow
and rustfmt flagged an assertion. The offline follow-up narrows the workflow
exception to one exact reviewed file and fixes that assertion. Follow-up Rust
results are pending; Svelte build/check, browser/mobile and production remain
unverified for this patch.

## ThinkPad pilot · Cloudflare live · 2026-12-18 ICT
[Source b796167](https://github.com/kimdat546/infrastructure/commit/b796167b1f632718b09186ca26b09b922737adfe) and [runbook](runbooks/THINKPAD_PILOT.md). Owner approved the dedicated D1, exact telemetry hostname, receiver and dashboard release. Both Workers serve 100% of their respective traffic. All four retrieved module hashes matched. Seven intake checks and sixteen owner-gate redirects passed. Both tables remained empty. No device key, release offer, host install, scheduled sender, paid upgrade, ACL or apex/wildcard change. Workers and D1 aggregate estimates had headroom at preflight. Actual invoiced spend unknown.
Next, verify an ordinary-user sample on ThinkPad. Keep all credentials outside Git. Require host approval before system installation and timer activation. Register only the public device key, verify a single receipt in Machines and Activity, then review retention and traffic limits before scheduling. No AI caller attribution or remote execution.

## 2026-12-18 ICT — Private dashboard

[infra.hypercoding.dev](https://infra.hypercoding.dev) runs the private dashboard from [b796167](https://github.com/kimdat546/infrastructure/commit/b796167b1f632718b09186ca26b09b922737adfe) at 100% traffic. The existing Rust Wasm v6 API is byte-identical. The TypeScript bridge serves four additional owner-only GET paths. All three downloaded module hashes matched and all 16 anonymous HTTPS checks redirected to Access. The email form returned 200. Owner sign-in was confirmed on the original release. Authenticated tests for this revision used local signed fixtures.

[Machines](https://infra.hypercoding.dev/machines/) previews local agent JSON in memory. The Rust binary supports bounded CPU, memory, disk, network and uptime samples. The static Linux x86-64 package ran in an isolated Linux environment. macOS parsing has fixture coverage only. A disposable Rust signature passed through the separate receiver to local D1. No device was connected or installed. Dedicated ingress and D1 are live with no device keys or release offer. See [machine telemetry](runbooks/MACHINE_TELEMETRY.md).

[Activity](https://infra.hypercoding.dev/activity/) shows up to 20 agent events including issues and eight separate provider observations. Only successful provider writes appear in the latter. [FinOps](https://infra.hypercoding.dev/finops/) adds a fixed snapshot of D1 row counts and R2 operations across seven full UTC days. The private STORAGE binding is separate from the trial and must be refreshed independently. No monetary values or quota balances are inferred. Keep private observations outside Git.

The approved external trial is limited to seven daily slots, pinned to [8fb20c6](https://github.com/kimdat546/infrastructure/commit/8fb20c647591d349268a4ca33f4db5db928f4570). After release the pinned operator validated the live Rust module and provider aggregates in read-only mode. The first scheduled write was still pending at this checkpoint. Verify its receipt separately. Do not backfill or renew automatically.

Earlier release passed 108 Rust tests, Clippy, fmt, Wasm checks, 21 TypeScript tests, Svelte checks, both builds, 4 demo and 4 private browser cases, local signed origin, workerd and Chromium on eight routes. An initial receiver test rejected streamed requests with no Content-Length. Bounded streaming and size checks now pass. Protected browser checks covered remote fixtures, local preview without upload and the real aggregate snapshot in an isolated runtime. No new CI workflow. See [release and recovery](runbooks/PRIVATE_DASHBOARD.md).

Next, verify the trial receipt and billing scope. Before remote enrollment, confirm approved private access to a pilot host, validate counters there and review separate ingress and key provisioning. Keep Docker and MCP execution paused. No paid resources or general job dispatch. Target USD 0 incremental spend.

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
