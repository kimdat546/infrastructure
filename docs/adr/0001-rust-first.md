# ADR 0001 — Rust-first infrastructure

Status: accepted by owner, 2026-12-17. Implementation staged; not cut over.
Baseline: aaca56efa0dccd966a6a1b3e4297d951f5932aab (69 files; 21 .mjs, including 7 test files; no active workflows).

## Decision
Rust is the primary infrastructure language: provider adapters, FinOps, orchestration, policy, job lifecycle, CLI and native agents. Use Cargo workspace with runtime-independent domain core. TypeScript is reserved for the future SvelteKit dashboard/presentation layer; UI is not an authority for authorization or cost policy. Prefer workers-rs for future Cloudflare control plane, subject to native/Wasm validation and runtime limits. No Go or Rust frontend in initial scope. Python validator remains until equivalent behavior is verified. Preserve Markdown/JSON/YAML contracts.

## Rationale and tradeoffs
Rust enums, explicit errors and ownership suit state machines and native/Wasm code sharing. Go would offer faster builds and simpler infrastructure development; Rust was selected for typed domain modeling and shared core, not demonstrated runtime savings. No measured performance or cost advantage yet. Avoid adding crates until needed. Proposed runtime dependencies (Serde, Tokio, Reqwest, Clap, tracing, workers-rs) are not approved or installed by this ADR.

## Boundaries
Core: no network, filesystem, clock I/O, process, secrets, platform SDK or async runtime. Inject verified observations and time explicitly. Native adapters own HTTP, time, storage and process interactions. Wasm adapters use platform bindings and must not import native-only dependencies. Frontend consumes versioned OpenAPI/JSON schemas and generated client types; server validates all inputs. Never treat static types or caller flags as authenticated evidence.

## Safety and rollout
Keep all 21 JS modules and tests at existing paths as reference; no deletion, movement or behavior change before parity. Preserve reports and unknown fields, approval gates, no paid overage, provider identity, TTL, ownership, ambiguous-create no-retry, protected resources, journal and lock semantics. Existing Phase 3E template remains inert; pause activation pending migration parity, fresh quota and separate reviewed run authorization for Rust. Prior approval does not authorize a different Rust workflow. No deployment, cloud resource creation or new live provider API calls. Rust code cannot enable compute. Shared state is design only; provider hard stop, full Docker v0 schema and authoritative identity are unresolved.

## Acceptance
R0 accepted. R1 minimal dependency-free scaffold staged; compile/test and Wasm checks pending because local rustc/cargo are unavailable. R2–R5 migrate one module at a time; use captured mock fixtures, sanitized expected JSON, error cases and state transitions from JS. R6 validate native and Wasm targets and integration/security; R7 review parity, pin reviewed toolchain/dependencies, replace inert templates only after approval, retain rollback. No production cutover, paid CI, remote compute or agent installation in this decision.
