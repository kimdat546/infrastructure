# Personal Infrastructure Control Center

Rust-first infrastructure management for personal development, build/test/deploy, inventory and FinOps, with a SvelteKit/TypeScript dashboard. Target USD 0 incremental cash spend; unknown never means zero.

Live (owner-reported/historical, see [PROJECT_STATE.md](PROJECT_STATE.md)): [infra.hypercoding.dev](https://infra.hypercoding.dev) serves the private dashboard from [b796167](https://github.com/kimdat546/infrastructure/commit/b796167b1f632718b09186ca26b09b922737adfe) behind Cloudflare Access; the telemetry receiver and D1 are live; the ThinkPad agent/updater are prepared. The MCP Worker source (`apps/mcp`) is ready offline but not deployed.

## Start here
- [SESSION_HANDOFF.md](SESSION_HANDOFF.md) — exact resume point.
- [ROADMAP.md](ROADMAP.md) — milestones and acceptance gates.
- [PROJECT_STATE.md](PROJECT_STATE.md) — current evidence and blockers.
- [AGENTS.md](AGENTS.md) — operating/safety rules and the owner automation policy.
- [MEMORY.md](MEMORY.md) — stable decisions.
- [Architecture ADR](docs/adr/0001-rust-first.md), [design system](DESIGN.md).
- [Dashboard](apps/dashboard/README.md), [private dashboard runbook](runbooks/PRIVATE_DASHBOARD.md), [machine telemetry](runbooks/MACHINE_TELEMETRY.md), [ThinkPad pilot](runbooks/THINKPAD_PILOT.md), [MCP multi-client](runbooks/MCP_MULTI_CLIENT.md).
- [Inventory](inventory/README.md), [policies](policies/README.md), [costs and connections](runbooks/COSTS.md), [changelog](CHANGELOG.md).

## Layout
- `crates/infra-core`: platform-independent primitives (FinOps report, provider status, Docker inventory summaries).
- `crates/infra-finops-json`: bounded JSON adapters, `infra` CLI (demo, FinOps fixture/live, inventory validate, read-only Docker list), MCP policy/auth/protocol and multi-client code.
- `crates/infra-edge`, `crates/infra-mcp-edge`: Wasm for the dashboard and MCP Workers; `crates/infra-api`: native API; `crates/infra-native`: ThinkPad `infra-agent` and `infra-updater`.
- `apps/`: dashboard (SvelteKit), edge/telemetry/MCP Workers (TypeScript).

The M3–M6 offline fixtures were removed on 2026-12-19; those milestones are to be built for real (see ROADMAP.md).

## Validation
CI (`.github/workflows/ci.yml`, secret-free) runs Rust fmt/clippy/test, `infra inventory validate`, the Wasm build, dashboard checks and `scripts/validate_edge.sh`. Locally: `bash scripts/validate_rust_offline.sh` and `bash scripts/validate_edge.sh`. No remote shell, secret vault or automatic deployment.
