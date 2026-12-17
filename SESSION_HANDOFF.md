# Active session handoff — Infrastructure
**2026-12-18 ICT.** Read this first, then [AGENTS.md](AGENTS.md), [ROADMAP.md](ROADMAP.md), [PROJECT_STATE.md](PROJECT_STATE.md).

## Mission and owner decisions
- Build a usable personal Infrastructure Control Center for AI-assisted development, build/test/deploy and cost visibility. USD 0 incremental cash target; unknown is not zero.
- Owner delegates routine development, isolated testing, reviewable commits; no repetitive small-step approvals. No paid upgrade/overage, production/DNS/ACL changes, secret disclosure or existing resource mutation outside scope.
- Owner now explicitly requires complete Rust-first + TypeScript migration and removal of old hand-authored JavaScript after replacement acceptance. Preserve independent fixtures, safety and rollback; no bulk deletion of unmatched logic. Backend/tooling Rust; frontend SvelteKit TypeScript; generated JS/third-party JS are not source violations.
- MCP/Docker runtime/orchestration development remains paused until a concrete need; offline migration/retirement work is allowed. Do not reconnect or change deployed MCP just to migrate a language. Avoid tooling for its own sake.
- Vietnamese communication; repository continuity rather than assuming automatic memory.

## Resume and evidence
- Inventory migration: [CI 50136075898](https://github.com/kimdat546/infrastructure/actions/runs/50136075898) on d3ff6e7 passed all gates, 51 Rust tests and exact Python/Rust validator stdout comparison. Python source retired; `infra inventory validate` now canonical. Post-removal CI pending. JS count still 41.
- Latest migration batch: [CI 50134168350](https://github.com/kimdat546/infrastructure/actions/runs/50134168350) on fd199789. 47 Rust, 7 TypeScript and 3 Chromium tests passed. Two frontend CJS tests ported to TypeScript and FinOps fixture converter replaced by Rust cross-check; three old sources retired. 41 legacy JS files remain; final deletion-tree [CI 50134635458](https://github.com/kimdat546/infrastructure/actions/runs/50134635458) passed all gates on 8b7db08. Next complete FinOps report/CLI parity, then Docker offline domain/adapter parity; paused MCP needs retirement/replacement review, not live work.
- Active branch `phase-2/cloudflare-billing`, draft [PR #1](https://github.com/kimdat546/infrastructure/pull/1); verify actual head. Temporarily public per owner; no auto merge/deploy. Keep private observations/secrets out of public source/logs.
- Latest verified implementation: visual CI [50130079564](https://github.com/kimdat546/infrastructure/actions/runs/50130079564), source c21b525; screenshots checkpoint b458f2b61a0e6c3c4bf62c3572b3726b04ab2854. 46 Rust, 3 TS integration, 3 Chromium tests; native/Wasm, lint, fmt, Svelte build pass. Two synthetic routes, no authenticated live API. Prior source and test history in [PROJECT_STATE.md](PROJECT_STATE.md).
- Rust adapters handle six fixed GitHub/Cloudflare endpoints offline; native curl implementation not live-tested. CLI demo only. Current quota/invoice unverified, live spending/compute locked. GitHub standard public CI viable for bounded code-only validation.
- Next: migration batches and reusable read-only screens (Compute/Policies first), then remaining routes and private authenticated MVP. See [migration plan](runbooks/RUST_MIGRATION.md) for legacy removal criteria and exact batches. Do not mistake a prototype or offline test for production.
- Existing deployed MCP remains untouched, connection expired in prior context, Docker flags false at last verified checkpoint. Old exposed-token revocation not independently verified; never use the old token or deploy credential-bearing version. Prior detail in [immutable handoff](https://github.com/kimdat546/infrastructure/blob/b458f2b61a0e6c3c4bf62c3572b3726b04ab2854/SESSION_HANDOFF.md).

## Maintenance
After each substantive session update this concise checkpoint, current evidence in PROJECT_STATE.md, append CHANGELOG.md; stable decisions only in MEMORY.md. Record actual run status, source SHA, costs as known/unknown, blockers, exact next work. Old historical documents stay accessible by immutable Git revision.
