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
- [infra.hypercoding.dev](https://infra.hypercoding.dev) runs on Cloudflare Workers at [dc70e26](https://github.com/kimdat546/infrastructure/commit/dc70e2613ca0709c8a036943e8604f9ba5115521). Rust Wasm generates the read-only API. TypeScript handles HTTP, Web Crypto, one D1 read per authenticated dashboard API request and the private SvelteKit build. No VPS or Tunnel is required.
- The owner confirmed sign-in on the original release. On this revision, verified the exact hostname, single-owner OTP policy, 15-minute sessions, disabled workers.dev and previews, dedicated D1 binding, one active version at 100% and SHA-256 of all three modules. All 12 anonymous HTTPS probes redirected to Access. The login page returned 200. Authenticated browser checks used local signed fixtures.
- One operator invocation collects scoped GitHub, Vercel and Cloudflare aggregates, validates them with Rust and the Wasm client preflight and can append one new D1 observation. A live validation and one insert with exact read-back succeeded. Refresh in the UI only reloads D1. No recurring job or Worker provider credentials. Stored observations are marked stale at 24 hours.
- Overview, Compute and FinOps show the owner-reported Workers Free daily reference with 70%, 90% and 100% thresholds. A closed UTC window is marked separately. Daily estimates and the 7/30-day charts cannot establish remaining quota or authorize jobs. Billing, eligible credit and exact spend remain unknown.
- Passed 103 Rust tests, fmt, Clippy, Wasm build, 14 TypeScript tests, both SvelteKit builds, Svelte check, 4 demo and 3 private browser cases, signed native and workerd suites across all eight routes. Chromium initially rejected inline threshold marker styles. Replaced them with CSS classes or selectors and reran the protected suite successfully. Verified the stored observation on all three chart screens with signed local Chromium. See [release and recovery](runbooks/PRIVATE_DASHBOARD.md).
- Next for M2, verify billing access, account and period before reporting costs. Keep recurring sync paused until a scoped runner and bounded schedule are approved. Complete access-denial and accessibility reviews. Keep private machines disconnected and Docker, MCP and job execution paused. Target USD 0 incremental spend.
- Migration accepted offline, all 44 legacy JS files retired. Keep native loopback and Worker acceptance distinct. The signed test fixtures are never production credentials.
- MCP is read-only. Prior token revocation remains unverified. Never use an exposed token.

## Maintenance
After each substantive session update this concise checkpoint, current evidence in PROJECT_STATE.md, append CHANGELOG.md; stable decisions only in MEMORY.md. Record actual run status, source SHA, costs as known/unknown, blockers, exact next work. Old historical documents stay accessible by immutable Git revision.
