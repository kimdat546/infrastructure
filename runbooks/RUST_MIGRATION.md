# Rust-first migration — completion plan
**2026-12-18 ICT.** Owner explicitly requires complete Rust + TypeScript source migration, including removal of old JS after acceptance. [Architecture ADR](../docs/adr/0001-rust-first.md); [historical migration evidence](https://github.com/kimdat546/infrastructure/blob/b458f2b61a0e6c3c4bf62c3572b3726b04ab2854/runbooks/RUST_MIGRATION.md).

## Definition of done
- All maintained backend/provider/policy/lifecycle/CLI/native/tooling code in Rust; frontend and frontend tests in TypeScript/Svelte. No tracked hand-authored .js/.mjs/.cjs source in final active tree. Generated browser JS and third-party dependencies are expected, not a target for deletion. Declarative files and thin shell glue remain.
- Preserve behavior, schemas, errors, redaction, scope, cost/ownership/TTL/deny gates; independently captured expected fixture data must not be regenerated from implementation under test as its own oracle. Compare old/new outputs and negative paths; record exact source and CI evidence before deleting old source.
- Update all imports, tests, runbooks, inert templates, CI steps and callers before removal; review tracked tree and reference scan. Historical Git remains available for rollback; never rewrite public history as a migration action.
- Rust dependencies/toolchain locked and reviewed (license/advisories/transitives/MSRV); test native and Wasm. Exact toolchain pin still pending. Security/runtime acceptance separate from offline parity.
- Paused MCP/Docker operational work stays paused. Retire unused historical worker variants only after explicit documented no-consumer/rollback decision; deployed version remains unchanged until approved replacement or retirement. Do not turn a language migration into new infrastructure work.

## Inventory at pre-consolidation checkpoint
44 tracked JS-family source files: 9 FinOps, 14 Docker, 16 MCP, 3 scripts, 2 frontend tests. Counts are a source inventory, not a progress percentage.
| Batch | Source | Replacement / gap |
|---|---|---|
| R1 | Cargo workspace | Implemented and CI tested; exact toolchain pin pending |
| R2 | packages/finops (9 .mjs logic/CLI/test files) | Typed Rust domain, JSON and six fixed routes tested offline; full legacy reports and explicit CLI verified offline; legacy source retired; actual HTTPS/security acceptance remains |
| R3–R5 | packages/compute/docker (14 .mjs) | Rust discovery, rates, credit, lifecycle, coordination and native store partial; 27 discovery/list/contract wire cases matched offline; digest, injected transport, durable typed codec, CLI and fault-path parity outstanding; no live execution |
| R6 | scripts fixture tools; frontend .cjs tests; inventory Python validator | Port frontend tests to TS and tooling to Rust; retain immutable independent JS oracle fixtures and source until replacements pass; Python validator replaced by Rust CLI |
| R7 | packages/control-plane/mcp (16 .mjs worker/auth/tools/tests and any TS transport) | Operationally paused; decide minimal Rust replacement vs historical variant retirement with equivalent auth/deny behavior; never deploy or unlock as part of migration |
| R8 | Final cutover | All tracked legacy JS removed from active source tree, references updated, full suite and security review, documented rollback, no old entrypoints; approved runtime rollout separately |

## Accepted retirement batches
- Batch C: 41 → 31 JS files. Full Rust FinOps report and explicit native CLI, 28 complete oracle cases, old Node tests and Rust injected transport verified in CI 50138418896; two Rustfmt hunks corrected. Removed nine FinOps JS sources + generator; historical immutable oracle and frozen fixtures retained. Final post-removal [CI 50138967428](https://github.com/kimdat546/infrastructure/actions/runs/50138967428) green on 4d1ae5f. Python-only removal verified by CI 50136583791. Remaining Docker 14, MCP 16, Docker generator 1. No runtime cutover.
- Batch B: Python inventory/policy validator ported to Rust CLI; 51 Rust tests and byte-for-byte old/new CLI stdout comparison passed in [CI 50136075898](https://github.com/kimdat546/infrastructure/actions/runs/50136075898). Retired Python source; post-removal CI 50136583791 green. Historical pinned Docker template is not an active consumer. JS count unchanged at 41.
- Batch A: 44 → 41 tracked legacy JS sources. Two frontend .cjs tests now strict TypeScript .cts; Rust fixture-format test replaces JS TSV converter while retaining independent expected JSON/TSV. Green [CI 50134168350](https://github.com/kimdat546/infrastructure/actions/runs/50134168350) on fd199789, final deletion-tree [CI 50134635458](https://github.com/kimdat546/infrastructure/actions/runs/50134635458) green on 8b7db08. Remaining: FinOps 9, Docker 14, MCP 16, independent oracle generators 2. No live changes.

## Current validation
Docker wire projections: [CI 50140790334](https://github.com/kimdat546/infrastructure/actions/runs/50140790334) green on ef3a2b5, 55 Rust tests, 27 new independent synthetic cases; legacy Docker sources retained. No live transport or digest/codec integration. Frontend all eight routes implemented; [CI 50141230562](https://github.com/kimdat546/infrastructure/actions/runs/50141230562): all gates pass, including 4 Chromium tests.

Prior FinOps retirement [CI 50138967428](https://github.com/kimdat546/infrastructure/actions/runs/50138967428): 54 Rust, 7 TS, 3 Chromium tests, native/Wasm/fmt/Clippy/build and source checks pass. FinOps: 28 full independent cases + 16 projection cases, legacy source retired offline; native HTTPS still unverified. Docker 40 rates and 22 credit vectors; retain remaining independent generator until Docker acceptance. No Python source. 31 JS remain (14 Docker, 16 MCP, 1 generator). Exact toolchain/security review pending.

## Execution order
1. Port low-risk frontend tests/fixture tooling, verify and remove accepted legacy files. Preserve original independent oracle generators until final acceptance of their dependent domains.
2. FinOps report/CLI source migration accepted offline; native HTTPS/security acceptance separate. Do not call live API with secrets in public CI.
3. Finish Docker domain/codec/adapters offline, using original fixtures and tests; execution remains locked.
4. Assess paused MCP modules: preserve auth/scope/deny behavior if still required; retire obsolete code only with evidence and rollback. No new deployment.
5. Final source/reference scan, native/Wasm/frontend/contract/security audit, remove remaining old source only when accepted. No automatic production cutover.

Progress is categorical by gate, not a guessed percentage. Record each completed batch in PROJECT_STATE/CHANGELOG.
