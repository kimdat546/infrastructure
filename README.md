# Shared infrastructure control plane

Rust-first infrastructure management for multi-project development, build/test/deploy, inventory and FinOps, with a SvelteKit/TypeScript dashboard. Target USD 0 incremental cash spend; unknown never means zero.

[Current evidence](PROJECT_STATE.md) (2026-12-19) covers the [private dashboard](https://infra.hypercoding.dev) behind Access, deployed PWA and live provider reads, and signed telemetry from Mac, ThinkPad and VPS to D1. See the dated owner and updater evidence and outstanding production checks in PROJECT_STATE.

## Start here
- [Platform contract and delivery sequence](runbooks/SHARED_PLATFORM.md): what callers can do today and what still needs implementation.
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

See [bounded jobs](runbooks/M3_JOBS.md), [Worker releases](runbooks/RELEASE.md) and the [provisional placement report](reports/m6/2026-12-19-placement.md). MCP multi-client rollout and Docker execution remain paused.

## Validation
CI (`.github/workflows/ci.yml`, secret-free) runs Rust fmt/clippy/test, `infra inventory validate`, the Wasm build, dashboard checks and `scripts/validate_edge.sh`. Locally: `bash scripts/validate_rust_offline.sh` and `bash scripts/validate_edge.sh`. No remote shell, secret vault or automatic deployment.
