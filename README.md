# Personal Cloud Infrastructure

Private control-plane repository for kimdat546. Phase 1 began as documentation and inventory only. The active draft PR includes later offline and isolated development work; nothing in this repository is deployed automatically.

## Start here
0. [SESSION_HANDOFF.md](SESSION_HANDOFF.md) — current checkpoint, active branch, verified evidence and exact resume actions; read this first.
1. [AGENTS.md](AGENTS.md) — operating rules for humans and coding agents.
2. [PROJECT_STATE.md](PROJECT_STATE.md) — current state, blockers, next action.
3. [MEMORY.md](MEMORY.md) — durable technical context, not secrets.
4. [ROADMAP.md](ROADMAP.md) — acceptance gates for each phase.
5. [Inventory](inventory/README.md) and [policies](policies/README.md).
6. [Connection runbook](runbooks/CONNECT.md) and [cost runbook](runbooks/COSTS.md).

Architecture: Cloudflare first for compatible web workloads; GitHub for source and CI; VPS for persistent production; ThinkPad for private AI services; Mac/OrbStack for Coolify management; Vercel optional; Docker cloud sandboxes for approved temporary compute only.

This repository is not a live dashboard, remote shell, secret vault or permission boundary. Access to a GitHub repository does not imply access to the tailnet or to billing. No cloud resources, runners, agents, deployment hooks or scheduled jobs are created in Phase 1.

All snapshots are dated; unknown is not zero. Keep inventory sanitized and verify freshness before a decision. See [CHANGELOG.md](CHANGELOG.md).

## Architecture and design decisions
[ADR 0001 — Rust-first](docs/adr/0001-rust-first.md) · [Design system](DESIGN.md) · [Rust migration](runbooks/RUST_MIGRATION.md). Existing JS reference remains intact; Rust scaffold pending compile/test. Dashboard is planned only.
