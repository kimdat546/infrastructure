# Personal Infrastructure Control Center

Rust-first infrastructure management for personal development, build/test/deploy, inventory and FinOps, with a SvelteKit/TypeScript dashboard. Target USD 0 incremental cash spend; unknown never means zero. [infra.hypercoding.dev](https://infra.hypercoding.dev) runs the private dashboard from [fddf1f4](https://github.com/kimdat546/infrastructure/commit/fddf1f4fe5827572101cea4c2497326dd6cc03d4) at 100% traffic. The existing Rust Wasm v6 API is byte-identical. The TypeScript bridge serves three additional owner-only GET paths. All three downloaded module hashes matched and all 15 anonymous HTTPS checks redirected to Access. The email form returned 200. Owner sign-in was confirmed on the original release. Authenticated tests for this revision used local signed fixtures.

See [machine telemetry](runbooks/MACHINE_TELEMETRY.md) for local preview and the isolated intake tests.

## Start here
- [SESSION_HANDOFF.md](SESSION_HANDOFF.md) — exact resume point.
- [ROADMAP.md](ROADMAP.md) — master objectives, milestones and acceptance gates.
- [PROJECT_STATE.md](PROJECT_STATE.md) — current evidence and blockers.
- [AGENTS.md](AGENTS.md) — operating/safety rules.
- [MEMORY.md](MEMORY.md) — stable decisions.
- [Architecture ADR](docs/adr/0001-rust-first.md), [migration](runbooks/RUST_MIGRATION.md), [design system](DESIGN.md).
- [Dashboard](apps/dashboard/README.md), [inventory](inventory/README.md), [policies](policies/README.md), [connections](runbooks/CONNECT.md), [costs](runbooks/COSTS.md), [changelog](CHANGELOG.md).

## Current development
Active branch `phase-2/cloudflare-billing`, draft [PR #1](https://github.com/kimdat546/infrastructure/pull/1). Repository temporarily public for bounded CI; no secrets/private observations in new public outputs. Main is older foundation.

Rust workspace: infra-core (platform-independent), infra-finops-json (bounded JSON/adapters, offline validator and explicit read-only FinOps CLI), infra-native (typed native journal). FinOps, Docker, validation/tooling and native MCP source migration accepted offline; zero tracked legacy JS/Python, 44/44 removed. [CI 50151632442](https://github.com/kimdat546/infrastructure/actions/runs/50151632442) green. Deployed MCP runtime unchanged. The [private dashboard](runbooks/PRIVATE_DASHBOARD.md) shows provider counts, daily thresholds and 7/30-day Workers traffic from D1. The [operator](runbooks/PRIVATE_DASHBOARD.md#clean-session-validation-and-bounded-trial) can validate all three providers in a clean Node 24 session and report aggregate D1 row usage. Owner sign-in confirmed on the initial release. [Rendered preview](apps/dashboard/docs/preview/overview-light.jpg). See the migration plan for remaining runtime checks.

Validation: `bash scripts/validate_rust_offline.sh` with trusted Rust toolchain and locked cached dependencies; see dashboard README for local build/browser tests. Do not run old live scripts or enable workflows merely to validate. No remote shell, secret vault or automatic deployments.
