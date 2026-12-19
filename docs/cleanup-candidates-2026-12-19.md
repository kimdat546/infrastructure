# Cleanup candidates — 2026-12-19

Report only. **Nothing here has been deleted.** Every deletion needs its own PR after the owner reviews this list.

Basis: `main` at `8c68aa2`. The agent inbox is excluded because PR #10 removes it. Line counts come from `wc -l`.

Caller analysis was done with grep and by reading the code across `crates/`, `apps/`, `scripts/`, `.github/workflows/ci.yml`, `templates/` and `inventory/`. "Tests still pass" is inferred from that analysis: no deletion was trial-built. Each deletion PR must run the full CI.

Verdicts:
- **SAFE TO DELETE**: nothing live or in CI depends on the item. Its removal needs only the registration edits listed with it.
- **NEEDS OWNER DECISION**: the reason is given in the row.

## What is live (determines "no live use")
- **Dashboard Worker** (`infra.hypercoding.dev`, `crates/infra-edge` → `apps/edge`): depends only on `serde_json`, not on `infra-core` or `infra-finops-json`.
- **Telemetry receiver** (`apps/telemetry`): TypeScript only.
- **ThinkPad bins** `infra-agent` and `infra-updater`: do not import the `infra_native` library or `infra_core`.
- **MCP Worker source** (`apps/mcp` + `crates/infra-mcp-edge`): **not deployed**. It uses `mcp_protocol`, `mcp_auth` and `mcp_policy`.
- **CI** runs:
  - `cargo test --workspace`
  - `infra inventory validate`
  - `infra demo` (via `prepare-demo.sh`)
  - `infra finops github --fixture` (via `finops-browser.ts`)
  - `scripts/validate_edge.sh`

  No M3/M4/M5/M6 `--fixture` subcommand is invoked by CI or any script.

## 1. Dead code / unused modules

| Path | Lines | Reason | Verdict |
|---|---|---|---|
| `crates/infra-core/src/coordination.rs` | 228 | Referenced by nothing, not even a fixture. Only `lib.rs:7` declares it. | SAFE TO DELETE (remove the `lib.rs` line) |
| `crates/infra-native/src/lib.rs` + `journal_store.rs` + `durable_journal.rs` | 7 + 324 + 369 = 700 | Nothing imports `infra_native::`; only the modules' own tests use them | SAFE TO DELETE. The `infra-core` dependency in `infra-native/Cargo.toml` can be dropped in the same PR, with a `Cargo.lock` update because CI uses `--locked`. |
| `crates/infra-core/src/finops.rs` lines ~4–121 (`Amounts`, `BillingRow`, `UsageSummary`, `summarize_usage`, `UsageDay`, `DailyCoverage`, `normalize_days`) + their tests | ~170 | No callers outside the file. Only `ProviderStatus` and `combined_status` are live. | SAFE TO DELETE (item level) |
| `crates/infra-core/src/discovery.rs` lines ~3–39 (`Method`, `RequestSpec`, `REQUESTS`, `TIMEOUT_SECONDS`, `request_plan`) + test `four_fixed_routes_only` | ~47 | Unused; `docker_read` has its own routes | SAFE TO DELETE (item level) |
| `contracts/dashboard-demo-v1.schema.json` | 139 | No code, script or CI reference; `dashboard-contract.ts` enforces the contract | SAFE TO DELETE (documentation only) |
| `crates/infra-finops-json/src/mcp_clients.rs` (~16–395 authorize/registration/PKCE/redirect policy) + tests 425–761 | ~717 | Only `AuthServer` and `authorization_server_metadata` are wired (`mcp_protocol.rs:374`) | NEEDS OWNER DECISION: PR #6 multi-client work kept for a future authorization adapter |
| `crates/infra-native/src/bin/infra-agent.rs:38` `fn percentage`, `:55` `use super::*` | 7 | Not dead. On macOS they trigger clippy `-D warnings` errors because the code is Linux-only. | Fix rather than delete: gate them with `#[cfg(any(target_os = "linux", test))]` / `#[cfg(target_os = "linux")]` |

No dead files were found in the TS apps (`apps/edge`, `apps/mcp`, `apps/telemetry`, `apps/dashboard`, `tools/edge-qa-runner`).

These tests run only by hand from a runbook, not from CI or the validate scripts. They are not dead, but nothing runs them automatically:
- `apps/edge/worker-finops.test.ts` (247)
- `apps/dashboard/tests/github-billing.test.ts` (104)
- `apps/edge/miniflare-qa.test.ts` (30)
- `apps/telemetry/qa-samples.test.ts` (18)

## 2. Fixture-only code with no live use (M3 / M4 / M5 / M6)

Each item is reachable only from its own `--fixture` CLI subcommand and tests. No `ci.yml` edit is needed, so `CI_WORKFLOW_SHA256` stays as it is.

The code is technically **SAFE TO DELETE**. The owner still needs to sign off, because `ROADMAP.md` (~112–120, 209–210, 250, 296–329), `PROJECT_STATE.md` (66, 78–114) and `SESSION_HANDOFF.md:32` cite these commands and tests as offline acceptance evidence. They must be edited in the same PR.

| Path | Lines | Reason | Verdict |
|---|---|---|---|
| **M3 job review / receipts** | | | |
| `crates/infra-core/src/job_review.rs` | 434 | Used only by the finops-json `job_review` and `job_receipts_fixture` | SAFE TO DELETE (+ doc edits) |
| `crates/infra-core/src/github_receipts.rs` | 720 | Used only by `job_receipts_fixture` | SAFE TO DELETE (+ doc edits) |
| `crates/infra-finops-json/src/job_review.rs` | 63 | `infra jobs review --fixture` only | SAFE TO DELETE (+ doc edits) |
| `crates/infra-finops-json/src/job_receipts_fixture.rs` | 223 | `jobs receipts` / `jobs reconcile --fixture` only | SAFE TO DELETE (+ doc edits) |
| `crates/infra-finops-json/tests/job_review_cli.rs` | 143 | Tests the three subcommands above | SAFE TO DELETE (+ doc edits) |
| `crates/infra-finops-json/src/bin/infra.rs` 58–78, 190–196 | 28 | `jobs` branches and help | SAFE TO DELETE (+ doc edits) |
| *M3 subtotal* | *1,611* | | |
| **M5 release evidence / post-check** | | | |
| `crates/infra-core/src/release_evidence.rs` | 445 | Fixture-only; the real updater (`pilot.rs`) has its own verifier | SAFE TO DELETE (+ doc edits) |
| `crates/infra-core/src/release_postcheck.rs` | 604 | Used only by `release_postcheck_fixture` | SAFE TO DELETE (+ doc edits) |
| `crates/infra-finops-json/src/release_evidence_fixture.rs` | 201 | `releases review --fixture` | SAFE TO DELETE (+ doc edits) |
| `crates/infra-finops-json/src/release_postcheck_fixture.rs` | 139 | `releases postcheck --fixture` | SAFE TO DELETE (+ doc edits) |
| `crates/infra-finops-json/tests/release_evidence_cli.rs` | 62 | CLI test | SAFE TO DELETE (+ doc edits) |
| `crates/infra-finops-json/tests/release_postcheck_cli.rs` | 69 | CLI test | SAFE TO DELETE (+ doc edits) |
| `bin/infra.rs` 85–102, 181–186 | 24 | `releases` branches | SAFE TO DELETE (+ doc edits) |
| *M5 subtotal* | *1,544* | | |
| **M6 placement** | | | |
| `crates/infra-core/src/placement_evidence.rs` | 540 | Used only by `placement_evidence_fixture` | SAFE TO DELETE (+ doc edits) |
| `crates/infra-finops-json/src/placement_evidence_fixture.rs` | 131 | `placement review --fixture` | SAFE TO DELETE (+ doc edits) |
| `crates/infra-finops-json/tests/placement_evidence_cli.rs` | 66 | CLI test | SAFE TO DELETE (+ doc edits) |
| `bin/infra.rs` 103–111, 180 | 10 | `placement` branch | SAFE TO DELETE (+ doc edits) |
| *M6 subtotal* | *747* | | |
| **M4 private health** (same pattern) | | | |
| `crates/infra-core/src/private_health.rs` | 482 | Used only by `private_health_fixture`; the dashboard uses the TS `parseSample` | SAFE TO DELETE (+ doc edits) |
| `crates/infra-finops-json/src/private_health_fixture.rs` | 158 | `machines health --fixture` | SAFE TO DELETE (+ doc edits) |
| `crates/infra-finops-json/tests/private_health_cli.rs` | 72 | CLI test | SAFE TO DELETE (+ doc edits) |
| `bin/infra.rs` 79–84, 187–189 | 9 | `machines` branch | SAFE TO DELETE (+ doc edits) |
| *M4 subtotal* | *721* | | |

**M3 + M5 + M6 = 3,902 lines**, or 4,623 with M4. The earlier estimate was ~3,200; it likely left out the integration tests and the `bin/infra.rs` branches.

Registration edits:
- `infra-core/src/lib.rs`: the `pub mod` lines for these modules.
- `infra-finops-json/src/lib.rs` lines ~304–310.
- The `bin/infra.rs` branches listed above.

**Docker R3–R5 simulation chain** (accepted Rust replacement of the retired Docker JS; no live caller):

| Path | Lines | Reason | Verdict |
|---|---|---|---|
| `crates/infra-finops-json/src/docker_plan.rs` + `fixtures/migration/docker-plan-parity.json` | 243 + 1,104 | Only its own parity test calls it | NEEDS OWNER DECISION: accepted R3–R5 migration evidence (`runbooks/RUST_MIGRATION.md`). Docker work is paused, not cancelled. |
| `crates/infra-finops-json/src/docker_credit.rs` + `fixtures/migration/docker-credit-report-parity.json` | 113 + 676 | `assess_credit_json` is test-only | NEEDS OWNER DECISION (same reason) |
| `crates/infra-core/src/lifecycle.rs` | 639 | Used only by `docker_plan::create_intent` and `durable_journal` | NEEDS OWNER DECISION; orphaned only if those go |
| `crates/infra-core/src/compute.rs`, `credit.rs`, `tests/docker_parity.rs`, `fixtures/migration/docker-parity.tsv` | 491 + 208 + 82 + 43 | Used only by the chain above and its parity test | NEEDS OWNER DECISION |
| *Subtotal* | *3,599* | | |

**Keep** (live parity tests): `finops-parity.*`, `finops-wire-parity.json`, `mcp-*.json`, `docker-wire-parity.json`, `fixtures/finops/github-monthly-synthetic.json`.

**`inventory/docker-sandbox.json`** (304 lines): NEEDS OWNER DECISION. `inventory validate` reads it (in CI), so removing it requires editing `FILES` and the tests in `inventory.rs`.

## 3. Stale or duplicate runbooks, docs and reports

There are 20 runbooks. `inventory validate` does not read `runbooks/`, `docs/`, `reports/` or `templates/`.

| Path | Lines | Reason | Verdict |
|---|---|---|---|
| `runbooks/DOCKER_LIFECYCLE.md` | 12 | No inbound links; its migration section duplicates DOCKER_ADAPTER_PREPARATION | SAFE TO DELETE |
| `runbooks/DOCKER_ADAPTER_PREPARATION.md` | 28 | Node-era history; overlaps DOCKER_LIFECYCLE | NEEDS OWNER DECISION (Docker paused) |
| `runbooks/DOCKER_DISCOVERY.md` | 9 | Still describes `infra docker discover` | NEEDS OWNER DECISION |
| `runbooks/COMPUTE_SHARED_STATE.md` | 7 | Design that was never built | NEEDS OWNER DECISION |
| `runbooks/RUST_DEVELOPMENT_BUILDER.md` | 12 | Stale (`credit.mjs`, "no Rust evidence yet") | NEEDS OWNER DECISION (AGENTS.md still names the Large builder) |
| `runbooks/GITHUB_BILLING_403.md` | 47 | Investigation overtaken by run 50371587506; second half documents the live `finops github --fixture` | NEEDS OWNER DECISION (move the fixture half, then delete) |
| `runbooks/GITHUB_BILLING_BRANCH_CHECK.md` | 97 | Describes the removed `billing-read-once.yml` | NEEDS OWNER DECISION (ROADMAP M2 links it) |
| `runbooks/RUST_MIGRATION.md` | 45 | Migration finished | NEEDS OWNER DECISION (M1 acceptance evidence) |
| `runbooks/M3_JOB_REVIEW.md` + `GITHUB_JOB_EVIDENCE.md` | 42 + 68 | Duplicates: same fixture and commands; would go with the M3 code | NEEDS OWNER DECISION (ROADMAP M3) |
| `runbooks/M5_RELEASE_EVIDENCE.md`, `M6_PLACEMENT_EVIDENCE.md` | 127 + 88 | Would go with the M5/M6 code; the "approval gates" sections are replaced by the 2026-12-19 policy | NEEDS OWNER DECISION (ROADMAP anchors) |
| `runbooks/M4_PRIVATE_READ_ONLY.md` | 117 | Its "Later approval gates" section is replaced by the automation policy | NEEDS OWNER DECISION |
| `runbooks/PRIVATE_STATIC_ACCEPTANCE.md` | 46 | Its "Reproduce" steps overlap PRIVATE_DASHBOARD | NEEDS OWNER DECISION |
| `runbooks/CONNECT.md` + `COSTS.md` | 14 + 17 | Overlap each other; stale billing line | NEEDS OWNER DECISION (merge them) |
| `runbooks/PRIVATE_DASHBOARD.md` | 257 | Live, but ~30 lines of old deployment hashes; tells the reader to set `INFRA_EDGE_QA_RUNNER` to an external directory although `tools/edge-qa-runner` is in the repo | NEEDS OWNER DECISION (trim) |
| `runbooks/THINKPAD_PILOT.md` | 75 | Live; offline `release.ts sign` section replaced by GitHub Actions signing | NEEDS OWNER DECISION (trim) |
| `runbooks/MACHINE_TELEMETRY.md`, `MCP_MULTI_CLIENT.md` | 85 + 59 | Live | Keep |
| `README.md` | 21 | Stale: active branch is PR #1, dashboard is `fddf1f4` (ROADMAP: `b796167`) | NEEDS OWNER DECISION (rewrite) |
| `DESIGN.md` | 32 | "No live dashboard deployment" is stale | NEEDS OWNER DECISION (edit) |
| `docs/adr/0001-rust-first.md` | 29 | Status line "not cut over" is stale | NEEDS OWNER DECISION (edit) |
| `SESSION_HANDOFF.md` Next #1 | — | PR #4 already merged into `main` | Edit in the next handoff update |
| `crates/infra-core/README.md` | 9 | No refs; wholly stale ("0 compiled", "21 JS retained") | SAFE TO DELETE |
| `packages/README.md` | 5 | No refs; `packages/` holds only READMEs | SAFE TO DELETE |
| `crates/infra-finops-json/README.md`, `crates/infra-native/README.md` | 9 + 9 | No refs; partly stale | NEEDS OWNER DECISION (rewrite) |
| `packages/compute/docker/README.md`, `packages/control-plane/mcp/README.md` | 38 + 15 | Repeat CHANGELOG text | NEEDS OWNER DECISION |
| `packages/finops/**/README.md` | 17 | Linked from COSTS/CONNECT | NEEDS OWNER DECISION |
| `apps/dashboard/docs/preview/*.jpg` | binary | The dashboard README says they show the old two-route build | NEEDS OWNER DECISION |
| `reports/compute/` credit-control-offline, mcp-scaffold, phase3b-offline, phase3d-offline, r0-r1-preflight, rust-builder-preflight | 153 | Referenced nowhere; pre-Rust JS snapshots | SAFE TO DELETE |
| `reports/README.md` | 3 | No refs, stale | SAFE TO DELETE |
| `reports/compute/` docker-read-live, docker-read-preflight, mcp-autonomy-preflight, phase3e-preflight | 204 | Named in `inventory/docker-sandbox.json` | NEEDS OWNER DECISION |
| `reports/compute/mcp-protected-endpoint` | 30 | Deployment/version IDs of live `infra-mcp-dev` | NEEDS OWNER DECISION (rollback reference; keep) |
| `reports/compute/` 8 MCP/Rust checkpoints + phase3c-offline, rust-batch-domain, rust-credit-lifecycle | 517 | Only CHANGELOG/READMEs link to them | NEEDS OWNER DECISION (deleting breaks CHANGELOG links) |
| `reports/finops/2026-12-17-first-live-probe.json`, `second-live-probe.json` | 74 + 104 | Only sanitized records of live runs 50012850737 / 50015800381 | NEEDS OWNER DECISION (historical evidence) |
| `reports/finops/2026-12-18-infrastructure-baseline.json` | 159 | Input to `validate-preview.sh` | Keep |
| `reports/2026-12-18-wandering-tales-build-diagnosis.md` | 9 | Diagnosis of an external project | NEEDS OWNER DECISION |

## 4. Leftover branches on origin (list only; do not delete)

**Keep:** `ops/billing-read-once` (evidence of run 50371587506).

**Merged into `main`: 8 branches.** The PRs into intermediate branches all reached `main` via PR #1 and PR #9.

| Branch | Verdict |
|---|---|
| `access/github-idp` (PR #5) | Merged |
| `ci/pr-checks` (PR #4) | Merged |
| `mcp/agent-inbox` (PR #8) | Merged |
| `mcp/multi-client` (PR #6/#9) | Merged |
| `phase-2/cloudflare-billing` (PR #1) | Merged |
| `review/finops-offline` (PR #2) | Merged |
| `review/m2-synthetic-bridge` (PR #3) | Merged |
| `telemetry/history-retention` (PR #7) | Merged |

**Obsolete, net-zero diff against `main`: 3 branches.** Each added a one-shot workflow and then removed it.
- `phase-2/finops-live-once`
- `phase-2/finops-live-two`
- `phase-3/docker-read-once`

**Obsolete one-shot validation branches: 44.** Each adds a single `.github/workflows/*.yml` that ran once on 2026-12-18. No other content.

| Area | Branches (all under `phase-r/`) |
|---|---|
| Dashboard | `dashboard-all-1`, `dashboard-demo-1`, `dashboard-demo-2`, `dashboard-visual-1`, `dashboard-visual-2` |
| Docker | `docker-credit-1`, `docker-credit-2`, `docker-plan-1`, `docker-plan-2`, `docker-read-1`, `docker-read-2`, `docker-read-3`, `docker-retired-1`, `docker-wire-1`, `docker-wire-2` |
| Durable journal | `durable-journal-1`, `durable-journal-2` |
| FinOps | `finops-json-1`, `finops-json-2`, `finops-parity-1`, `finops-parity-2`, `finops-retired-1`, `finops-transport-1`, `finops-transport-2`, `finops-wire-1`, `finops-wire-2`, `finops-wire-3` |
| Inventory | `inventory-rust-1`, `inventory-rust-2`, `inventory-rust-3` |
| Legacy retirement | `legacy-retirement-1`, `legacy-retirement-2`, `legacy-zero-1` |
| MCP | `mcp-auth-1`, `mcp-auth-2`, `mcp-protocol-1` |
| Private API | `private-api-1`, `private-api-2` |
| Rust builds | `rust-offline-build-once`, `rust-validation-2` |
| SvelteKit dashboard | `sveltekit-dashboard-1`, `sveltekit-dashboard-2`, `sveltekit-dashboard-3`, `sveltekit-dashboard-4` |

**Unmerged content that differs from `main`: 4 branches, NEEDS OWNER DECISION.**

| Branch | What it holds |
|---|---|
| `phase-r/docker-rust-final-check` | 17 non-workflow files, 8 differ from `main` |
| `phase-r/mcp-policy-1` | Early `mcp_policy` versions; probably superseded |
| `phase-r/mcp-policy-2` | Early `mcp_policy` versions; probably superseded |
| `phase-r/private-static-1` | `infra-api` static assets + runbook edits, 4 files differ |

After PR #10 merges, `cleanup/remove-agent-inbox` becomes merged too.

## 5. Scripts and package dependencies nothing uses

| Path | Lines | Reason | Verdict |
|---|---|---|---|
| `templates/workflows/cloudflare-billing-read.yml.disabled` | 37 | Referenced nowhere | SAFE TO DELETE |
| `templates/workflows/finops-read.yml.disabled` | 39 | No path reference | SAFE TO DELETE |
| `templates/workflows/README.md` | 3 | Stale ("Phase 1") | SAFE TO DELETE |
| `templates/workflows/docker-discovery-once.yml.disabled` | 48 | Broken: runs the retired `packages/compute/docker/*.mjs`; named in `inventory/docker-sandbox.json` | NEEDS OWNER DECISION (needs an inventory edit) |
| `templates/workflows/docker-list-read.yml.disabled` | 42 | Named in the inventory `probe_template` | NEEDS OWNER DECISION |
| `templates/workflows/rust-offline-build-once.yml.disabled` | 30 | Goes with RUST_DEVELOPMENT_BUILDER | NEEDS OWNER DECISION |
| `scripts/test_release_signing.sh` | 27 | Referenced nowhere, not in CI; inline python3 + PyYAML. The only offline test of the `agent-release.yml` signing step. | NEEDS OWNER DECISION (wire into CI, or delete) |
| `scripts/validate_edge.sh`, `validate_rust_offline.sh`, `check_thinkpad.sh`, `setup_agent_release.sh`, `gen_mcp_service_tokens.sh`, `deploy/thinkpad/*` | — | Used by CI or runbooks | Keep |

**Package dependencies:** none are unused.
- `apps/dashboard` dev dependencies: 8, all used.
- `tools/edge-qa-runner`: only `miniflare`, which is used.
- `packages/finops/package.json`: does not exist.
- Rust crate dependencies are all used, except possibly the tokio `time` feature in `infra-api`. That one is unverified, because axum/hyper may need it.

## 6. Legacy JS still deployed for `infra-mcp-dev` (note only)

The live `infra-mcp-dev` Worker still runs the historical JS build. That build is owner-reported as `read_enabled:false`, with a ChatGPT-only redirect. Its deployment and version IDs are in `reports/compute/2026-12-17-mcp-protected-endpoint.json`.

That JS source was retired from the repo on 2026-12-18 and now exists only in git history. The Rust/Wasm replacement (`apps/mcp` + `crates/infra-mcp-edge`) is built and tested in CI but **not deployed**. Replacing the live Worker is an owner-reviewed deploy (`runbooks/MCP_MULTI_CLIENT.md`, *[chờ chủ] Deploy*).

No action is proposed here. Keep the report file as the rollback reference until the replacement is live.

## Estimated removable lines

| Group | Lines | Verdict |
|---|---|---|
| M3 + M5 + M6 fixture chain | 3,902 | SAFE TO DELETE (code); owner signs off on the ROADMAP/PROJECT_STATE edits |
| M4 fixture chain | 721 | SAFE TO DELETE (code); same doc edits |
| `coordination.rs` + `infra_native` library | 928 | SAFE TO DELETE |
| Dead items in `finops.rs` / `discovery.rs` + demo schema | ~356 | SAFE TO DELETE |
| Docs/reports/templates with no references | 261 | SAFE TO DELETE |
| **Safe subtotal** | **≈ 6,170** | |
| Docker R3–R5 simulation chain | 3,599 | NEEDS OWNER DECISION |
| Unwired `mcp_clients` policy | ~717 | NEEDS OWNER DECISION |
| Runbooks, READMEs, reports, templates, inventory (owner items) | ~2,500 | NEEDS OWNER DECISION |
| **Upper bound if everything goes** | **≈ 13,000** | |

The repo has ~40,200 tracked text lines in total.

Suggested order:
1. A PR with the SAFE items (code + matching doc edits), full CI.
2. One PR per owner decision.
3. Branch cleanup, done by the owner.
