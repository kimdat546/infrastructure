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
- [infra.hypercoding.dev](https://infra.hypercoding.dev) runs on Cloudflare Workers at [bfc7f40](https://github.com/kimdat546/infrastructure/commit/bfc7f402e1bc0a2ed0dd1526396ec858ef9ebbfe). Rust Wasm generates the read-only API. TypeScript handles HTTP, Web Crypto, one D1 read per authenticated dashboard API request and the private SvelteKit build. No VPS or Tunnel is required.
- The owner confirmed sign-in on the original release. On this revision, verified the exact hostname, single-owner OTP policy, 15-minute sessions, disabled workers.dev and previews, dedicated D1 binding, one active version at 100% and SHA-256 of all three modules. All 12 anonymous HTTPS probes redirected to Access. The login page returned 200. Authenticated browser checks used local signed fixtures.
- Overview, Compute and FinOps chart 7 or 30 complete UTC days of account Workers estimates, with week-over-week comparison, metric selector and daily table. The current partial day remains separate. A dedicated D1 database holds private aggregate observations. The Rust adapter validates the provider snapshot and daily GraphQL rows. The first observation was inserted and read back exactly. Refresh reloads the latest stored observation without redeploying. No background sync. Stale after 24 hours. Actual spend, quota and eligible credit remain unknown.
- Passed 101 Rust tests, fmt, Clippy, Wasm build, 7 TypeScript tests, both SvelteKit builds, Svelte check, 4 demo and 3 private browser cases, signed native and workerd suites across all eight routes. Local D1 tests include empty, duplicate, stale and malformed inputs. Verified the stored aggregate with signed local Chromium on all three chart screens. No new CI workflow. See [release and recovery](runbooks/PRIVATE_DASHBOARD.md).
- Next for M2, automate the collection step with scoped read-only credentials only after access and cost checks. Verify account, billing period and quota before reporting amounts or enabling alerts. Complete access-denial and accessibility reviews. Keep scheduled jobs, private machines, Docker and MCP execution paused. Target USD 0 incremental spend.
- Migration accepted offline, all 44 legacy JS files retired. Keep native loopback and Worker acceptance distinct. The signed test fixtures are never production credentials.
- MCP is read-only. Prior token revocation remains unverified. Never use an exposed token.

## Maintenance
After each substantive session update this concise checkpoint, current evidence in PROJECT_STATE.md, append CHANGELOG.md; stable decisions only in MEMORY.md. Record actual run status, source SHA, costs as known/unknown, blockers, exact next work. Old historical documents stay accessible by immutable Git revision.
