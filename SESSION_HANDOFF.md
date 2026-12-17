# Active session handoff — Infrastructure
**2026-12-18 ICT.** Read this first, then [AGENTS.md](AGENTS.md), [ROADMAP.md](ROADMAP.md), [PROJECT_STATE.md](PROJECT_STATE.md).

## Mission and owner decisions
- Build a usable personal Infrastructure Control Center for AI-assisted development, build/test/deploy and cost visibility. USD 0 incremental cash target; unknown is not zero.
- Owner delegates routine development, isolated testing, reviewable commits; no repetitive small-step approvals. No paid upgrade/overage, production/DNS/ACL changes, secret disclosure or existing resource mutation outside scope.
- Owner now explicitly requires complete Rust-first + TypeScript migration and removal of old hand-authored JavaScript after replacement acceptance. Preserve independent fixtures, safety and rollback; no bulk deletion of unmatched logic. Backend/tooling Rust; frontend SvelteKit TypeScript; generated JS/third-party JS are not source violations.
- MCP/Docker runtime/orchestration development remains paused until a concrete need; offline migration/retirement work is allowed. Do not reconnect or change deployed MCP just to migrate a language. Avoid tooling for its own sake.
- Vietnamese communication; repository continuity rather than assuming automatic memory.

## Resume and evidence
- Latest green source: [CI 50138967428](https://github.com/kimdat546/infrastructure/actions/runs/50138967428) on 4d1ae5f37fe1e9e0687356e19127e78f026caedd. 54 Rust, 7 TypeScript and 3 Chromium tests; check/fmt/Clippy/native/Wasm, Svelte build, frozen FinOps oracles and source-retirement checks pass. 28 complete FinOps report cases matched old Node and new Rust injected transport; 16 projection cases retained. Python validator and 13 of original 44 JS files retired. Exactly 31 JS remain (Docker 14, MCP 16, Docker oracle 1); no tracked Python. Full migration not complete.
- Active branch `phase-2/cloudflare-billing`, draft [PR #1](https://github.com/kimdat546/infrastructure/pull/1); verify current head. Temporarily public per owner. No auto merge/deploy. No active workflows on development branch; historical one-shot CI branches. Standard public runner compute expected zero, actual invoice unverified.
- Rust CLI: offline demo and inventory validation; explicit `finops github|cloudflare|collect --live` implementation tested with mocks, no real HTTPS transfer yet. Six fixed routes; live collection only after separate approval with private output. Current quota/invoice unknown, compute locked. No new dependencies.
- Frontend: Overview/FinOps synthetic-only, six routes remain. Visual CI 50130079564 and screenshots checkpoint b458f2b. No full accessibility audit or authenticated live API.
- Next: Docker offline domain/codec/adapter and journal parity; then retire/replace paused MCP modules with equivalent auth/deny behavior, preserve immutable rollback. Do not activate compute or MCP, remove unmatched logic or publish private evidence. Complete migration source scan and security review before MVP integration.
- Existing deployed MCP remains untouched; last verified flags false, prior connection expired. Old exposed token revocation unverified; never use that token or deploy old credential-bearing versions. Prior detail in [immutable handoff](https://github.com/kimdat546/infrastructure/blob/b458f2b61a0e6c3c4bf62c3572b3726b04ab2854/SESSION_HANDOFF.md).

## Maintenance
After each substantive session update this concise checkpoint, current evidence in PROJECT_STATE.md, append CHANGELOG.md; stable decisions only in MEMORY.md. Record actual run status, source SHA, costs as known/unknown, blockers, exact next work. Old historical documents stay accessible by immutable Git revision.
