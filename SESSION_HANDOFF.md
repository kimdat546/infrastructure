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
- [infra.hypercoding.dev](https://infra.hypercoding.dev) is deployed on Cloudflare Workers from [b7d4327](https://github.com/kimdat546/infrastructure/commit/b7d432744babed1b8df446f616cefdb31fea3b71). Rust WebAssembly generates the read-only API. TypeScript handles HTTP, Web Crypto and private static files. The Linux origin is optional. No VPS or Tunnel was used.
- Verified the exact custom domain, dedicated owner-only OTP Access app, 15-minute session, disabled workers.dev and previews, and matching digests of the three deployed modules. All 12 unauthenticated probes redirected to Access. The login form returned 200. An actual owner OTP and authenticated HTTPS session have not been verified.
- The private dashboard uses a dated Cloudflare inventory snapshot with seven aggregate counts stored outside Git. It marks data stale at 24 hours. Refresh reloads the saved sample. No live billing, continuous sync, private machine access or job execution. Invoice and quota remain unknown.
- Local validation passed 92 Rust tests, fmt, Clippy, Wasm, 7 TypeScript tests, both SvelteKit builds, Svelte check, 4 demo and 2 mocked private Chromium tests, signed loopback and workerd suites across all 8 routes. No new CI run. See [release and recovery](runbooks/PRIVATE_DASHBOARD.md).
- Next, verify the genuine signed-in session without collecting credentials, then add reviewed read-only snapshot refresh, billing evidence and private telemetry. Maintain the USD 0 incremental cash target. Do not enable scheduled jobs, billable actions, Docker or MCP execution.
- Migration accepted offline, all 44 legacy JS files retired. Keep native loopback and Worker acceptance distinct. The signed test fixtures are never production credentials.
- MCP is read-only. Prior token revocation remains unverified. Never use an exposed token.

## Maintenance
After each substantive session update this concise checkpoint, current evidence in PROJECT_STATE.md, append CHANGELOG.md; stable decisions only in MEMORY.md. Record actual run status, source SHA, costs as known/unknown, blockers, exact next work. Old historical documents stay accessible by immutable Git revision.
