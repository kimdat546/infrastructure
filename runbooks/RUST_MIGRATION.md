# Rust migration — staged
- R0: accepted architecture ADR and DESIGN.md. Baseline 69 files, 14 JS logic/CLI + 7 tests, all preserved.
- R1: minimal workspace, integer microUSD, observation unknown/known and unconditional disabled execution scaffold. Validate offline on trusted installed toolchain; no CI without quota and separate approval. Pin exact toolchain and generated Cargo.lock once validated. No downloaded dependencies in R1.
- R2: port GitHub/Cloudflare FinOps and combined reporting. Fixtures for 403, malformed, pagination, partial data, no secret output.
- R3: port Docker metadata/discovery; preserve fixed auth POST and GET allowlist, size/time limits, no retries or redirects. No live request.
- R4: port lifecycle, cost/TTL, ownership and protected-resource guards, including failure paths.
- R5: port local journal and shared-state pure model; test durable writes, process contention, fencing, corruption, crash/ambiguous create and no auto-steal. Distributed backend still separate approval.
- R6: native and Wasm validation, JSON contract parity and security review. No native libraries in pure domain.
- R7: compare JS and Rust outputs and failure paths on identical fixtures, review all policies, preserve rollback and historical evidence. Update inert templates; no live Phase 3E until approved with fresh quota and pinned reviewed source. Do not infer hard-stop or identity.
Dependency policy: prefer std for pure code; justify each dependency, minimal features, pin generated lock, audit license/security/transitives and Wasm compatibility. No automatic upgrades, registry downloads or hosted CI without appropriate review. No secrets in fixtures. Do not add framework/server/Worker/frontend before needed.
