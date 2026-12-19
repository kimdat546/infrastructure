# ADR 0001 — Rust-first infrastructure

Status: accepted by owner, 2026-12-17; migration complete. Zero tracked legacy JS/Python since 2026-12-18 ([CI 50151632442](https://github.com/kimdat546/infrastructure/actions/runs/50151632442)); the dashboard runs on Workers with Rust Wasm. Unused offline fixtures and the Docker simulation were removed on 2026-12-19 (last revision `5975d01`).
Baseline: aaca56efa0dccd966a6a1b3e4297d951f5932aab (69 files; 21 .mjs, including 7 test files; no active workflows).

## Decision
Rust is the primary infrastructure language: provider adapters, FinOps, orchestration, policy, job lifecycle, CLI and native agents. Use Cargo workspace with runtime-independent domain core. TypeScript is reserved for the SvelteKit dashboard/presentation layer; UI is not an authority for authorization or cost policy. Prefer workers-rs for future Cloudflare control plane, subject to native/Wasm validation and runtime limits. No Go or Rust frontend in initial scope. Python validator replaced by tested Rust CLI on 2026-12-18. Preserve Markdown/JSON/YAML contracts.

## Rationale and tradeoffs
Rust enums, explicit errors and ownership suit state machines and native/Wasm code sharing. Go would offer faster builds and simpler infrastructure development; Rust was selected for typed domain modeling and shared core, not demonstrated runtime savings. No measured performance or cost advantage yet. Avoid adding crates until needed. Proposed runtime dependencies (Serde, Tokio, Reqwest, Clap, tracing, workers-rs) are not approved or installed by this ADR.

## Boundaries
Core: no network, filesystem, clock I/O, process, secrets, platform SDK or async runtime. Inject verified observations and time explicitly. Native adapters own HTTP, time, storage and process interactions. Wasm adapters use platform bindings and must not import native-only dependencies. Frontend consumes versioned OpenAPI/JSON schemas and generated client types; server validates all inputs. Never treat static types or caller flags as authenticated evidence.

## Safety and rollout
Retain each legacy JS module/test as independent reference until equivalent behavior and safety coverage are verified; then remove retired source and references in reviewable batches. Final maintained tree has Rust backend/tooling and TypeScript/Svelte frontend/tests, no hand-authored legacy JS. Preserve immutable history and independently captured fixtures. Preserve reports and unknown fields, approval gates, no paid overage, provider identity, TTL, ownership, ambiguous-create no-retry, protected resources, journal and lock semantics. Existing Phase 3E template remains inert; pause activation pending migration parity, fresh quota and separate reviewed run authorization for Rust. Prior approval does not authorize a different Rust workflow. No deployment, cloud resource creation or new live provider API calls. Rust code cannot enable compute. Shared state is design only; provider hard stop, full Docker v0 schema and authoritative identity are unresolved.

## Acceptance
R0 accepted. R1 workspace and native/Wasm CI validated; exact toolchain pin pending. R2 FinOps projection/full report/JSON/adapters and explicit CLI validated offline against independent fixtures; legacy FinOps source retired. Live transport/security acceptance pending; SvelteKit contract and offline demo implemented. R3–R5 Docker offline parity accepted and old Docker JS retired; native live transport and execution remain separate gates. Remaining MCP modules require independent auth and protocol parity. Migrate one module at a time; use captured mock fixtures, sanitized expected JSON, error cases and state transitions from JS. R6 validate native and Wasm targets and integration/security; R7 review parity, pin reviewed toolchain/dependencies, replace inert templates only after approval, retain rollback. No production cutover, paid CI, remote compute or agent installation in this decision.

Migration acceptance and batches: [historical runbook at `5975d01`](https://github.com/kimdat546/infrastructure/blob/5975d01/runbooks/RUST_MIGRATION.md). No architecture change authorizes a deployed runtime change.

2026-12-18: final MCP legacy source retirement candidate after native offline signature/protocol parity; no legacy JS/Python intended in maintained tree. Historical deployed Worker remains unchanged, runtime adapter and security acceptance separate. See the historical migration runbook and CI evidence.

Final source-retirement [CI 50151632442](https://github.com/kimdat546/infrastructure/actions/runs/50151632442) accepted on daf782a3e9427074f72477bfcf976a9b7e7ef4c2: zero tracked legacy JS/Python, 77 Rust, 7 TS and 4 Chromium tests. Native MCP protocol/auth are offline only, no Worker rollout. Runtime/security acceptance remains separate.

## Workers implementation, 2026-12-18

[infra.hypercoding.dev](https://infra.hypercoding.dev) is deployed on Cloudflare Workers from [b7d4327](https://github.com/kimdat546/infrastructure/commit/b7d432744babed1b8df446f616cefdb31fea3b71). Rust WebAssembly generates the read-only API. TypeScript handles HTTP, Web Crypto and private static files. The Linux origin is optional. No VPS or Tunnel was used. The small scalar Wasm interface uses existing serde_json with no additional registry crates. Workers Web Crypto validates Access signatures. Native network and process code stays out of the Wasm module. See [deployment boundaries](../../runbooks/PRIVATE_DASHBOARD.md).
