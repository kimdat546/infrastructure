# Active session handoff — Infrastructure
**2026-12-18 ICT.** Read this first, then [AGENTS.md](AGENTS.md), [ROADMAP.md](ROADMAP.md), [PROJECT_STATE.md](PROJECT_STATE.md).

## Mission and owner decisions
- Build a usable personal Infrastructure Control Center for AI-assisted development, build/test/deploy and cost visibility. USD 0 incremental cash target; unknown is not zero.
- Owner delegates routine development, isolated testing, reviewable commits; no repetitive small-step approvals. No paid upgrade/overage, production/DNS/ACL changes, secret disclosure or existing resource mutation outside scope.
- Owner now explicitly requires complete Rust-first + TypeScript migration and removal of old hand-authored JavaScript after replacement acceptance. Preserve independent fixtures, safety and rollback; no bulk deletion of unmatched logic. Backend/tooling Rust; frontend SvelteKit TypeScript; generated JS/third-party JS are not source violations.
- MCP/Docker runtime/orchestration development remains paused until a concrete need; offline migration/retirement work is allowed. Do not reconnect or change deployed MCP just to migrate a language. Avoid tooling for its own sake.
- Vietnamese communication; repository continuity rather than assuming automatic memory.

## Resume and evidence
- Active branch `phase-2/cloudflare-billing`, draft [PR #1](https://github.com/kimdat546/infrastructure/pull/1). Verify its current head. The repository is temporarily public, so keep private observations and credentials out of Git and builds.
- [infra.hypercoding.dev](https://infra.hypercoding.dev) runs on Cloudflare Workers at [54b881c](https://github.com/kimdat546/infrastructure/commit/54b881c75b343520ae4550b752d3fef433ec8bd6). Rust Wasm generates the read-only API. TypeScript handles HTTP, Web Crypto and the private SvelteKit build. No VPS or Tunnel is required.
- The owner confirmed sign-in on the original release. After the update we verified the dedicated one-owner OTP policy, 15-minute sessions, disabled workers.dev and previews, all three deployed module hashes, 12 of 12 redirects to Access and HTTP 200 for its login form. Signed local tests used fixtures. No owner session was replayed against this revision.
- [fa47647](https://github.com/kimdat546/infrastructure/commit/fa47647a322bb4b5cd68d2160e6e82899bdd64b8) added GitHub repository totals, Vercel production deployment outcomes and billing API availability. The current version adds estimated UTC-day Workers traffic for the account and dashboard. All figures come from a dated private snapshot. Refresh reloads the same sample until an operator replaces it. Data becomes stale at 24 hours. Invoices, eligible credit and remaining quota are unknown.
- Local checks passed for 96 Rust tests, 7 TypeScript tests, both SvelteKit builds, Svelte check, 4 demo and 3 mocked private Chromium cases, signed loopback and workerd tests across all eight routes. Snapshot preflight accepted two valid fixtures and the private sample, and rejected seven invalid cases. No new CI run. See [release and recovery](runbooks/PRIVATE_DASHBOARD.md).
- Next for M2, make the read-only refresh reproducible with reviewed Rust adapters and verify account and billing period before reporting costs. Complete access-denial, accessibility and dependency reviews. Keep private machines disconnected and job execution, schedules, Docker and MCP changes paused. Target USD 0 incremental spend.
- Migration accepted offline, all 44 legacy JS files retired. Keep native loopback and Worker acceptance distinct. The signed test fixtures are never production credentials.
- MCP is read-only. Prior token revocation remains unverified. Never use an exposed token.

## Maintenance
After each substantive session update this concise checkpoint, current evidence in PROJECT_STATE.md, append CHANGELOG.md; stable decisions only in MEMORY.md. Record actual run status, source SHA, costs as known/unknown, blockers, exact next work. Old historical documents stay accessible by immutable Git revision.
