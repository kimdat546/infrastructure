# Active session handoff — Infrastructure
**2026-12-19 ICT.** Read this first, then [AGENTS.md](AGENTS.md) (incl. *Chính sách tự động*), [ROADMAP.md](ROADMAP.md), [PROJECT_STATE.md](PROJECT_STATE.md). History: [CHANGELOG.md](CHANGELOG.md) and the [previous full handoff at `1299c4b`](https://github.com/kimdat546/infrastructure/blob/1299c4bf3368dbb12d47526db81ac728de37d5d2/SESSION_HANDOFF.md).

## Branches and PRs (observed via gh, 2026-12-19)
- PRs #1–#13 are merged into `main` (incl. multi-client MCP #6/#9, telemetry retention #7, agent-inbox removal #10, cleanup report #11, 7-day Access session #12, dashboard PWA #13 — [chờ chủ] deploy first, then set Access Session Duration to 7 days, see [runbook](runbooks/PRIVATE_DASHBOARD.md#access-session-length-7-days-with-fresh-re-auth-for-writes)).
- `feat/dashboard-live-data` → `main`: Worker fetches Cloudflare/GitHub live (secrets `CF_READ_TOKEN`/`GH_READ_TOKEN`), Cache API 1 h SWR, no D1 `observations` reads, operator path deleted. Source only. [chờ chủ] merge → deploy without `HISTORY` binding → verify → export 3 rows → confirm drop ([runbook](runbooks/PRIVATE_DASHBOARD.md#live-provider-data-option-a)).
- `cleanup/remove-redundant` merged into `main` as [PR #14](https://github.com/kimdat546/infrastructure/pull/14) (`2ba7cbe`).
- Remote branches: 55 merged/one-shot branches deleted 2026-12-19 (list + tip SHAs in CHANGELOG). Kept: `main`, `ops/billing-read-once` (evidence of run 50371587506; do not delete or push), `feat/*`, `cleanup/*`, and `phase-r/docker-rust-final-check`, `phase-r/mcp-policy-1`, `phase-r/mcp-policy-2`, `phase-r/private-static-1` (superseded, owner decides).

## Telemetry history/retention (2026-12-19, [PR #7](https://github.com/kimdat546/infrastructure/pull/7), merged)
Owner decision: samples 30 d, audit 90 d, auto-delete, no cron (5/5 free cron triggers used). Receiver appends `sample_history` per accepted sample and prunes ≤ hourly via `ctx.waitUntil` (≤500 rows/table/run). Read-only `/api/v1/machine-history` added; no UI yet. `validate_edge.sh` passed on Mac. **Not done:** apply `history.sql` + `retention-meta.sql` to live D1 *before* deploying the receiver (see runbooks/MACHINE_TELEMETRY.md#retention-and-history).

## Operating policy
Owner automation policy (2026-12-19) replaces the separate approval gates: the agent proceeds with code, tests, pushes, PRs, CI, deploys with automatic rollback and free-tier jobs, then logs and reports. Ask first only for real spend / plan upgrade / exceeding free tier, data deletion, internet exposure, new secrets or account connections, and merges to `main`. Goal: reuse existing resources, no added cost.

## CI (current)
- `.github/workflows/ci.yml`: `pull_request` + `push` on `main`, `review/**`, `mono/**`, `ci/**`; `contents: read`, no secrets, SHA-pinned actions, per-ref cancel-in-progress.
- Jobs: **rust** (fmt, clippy `-D warnings`, `cargo test --workspace`, `infra inventory validate`, `infra-edge` Wasm release build), **dashboard** (demo fixture, `npm ci`, check, build, Playwright Chromium), **edge** (`scripts/validate_edge.sh` with the locked Miniflare 3 runner in `tools/edge-qa-runner`).
- `inventory validate` accepts only SHA-pinned `agent-release.yml` and `ci.yml` (any edit to `ci.yml` must update `CI_WORKFLOW_SHA256` in `crates/infra-finops-json/src/inventory.rs`); it no longer reads the removed `inventory/docker-sandbox.json`.
- `billing-read-once.yml` removed so merging cannot leave a re-runnable secret-holding workflow; its content stays in git history.

## Milestones
| Milestone | State | Next live step (under automation policy) |
|---|---|---|
| M1 dashboard | Accepted; legacy JS retired; dashboard live | — |
| M2 private MVP | Offline accepted | Real Billing read blocked on owner credential remediation (secret entry → ask owner). |
| M3–M6 | Fixtures removed 2026-12-19 (last at `5975d01`); to be built for real | See open items in ROADMAP.md. |

## M2 · live Billing check blocked (2026-12-19 ICT)
Owner-triggered [run 50371587506](https://github.com/kimdat546/infrastructure/actions/runs/50371587506) returned `denied` for `2026-12` (exit 2; scope, SKU count, zero-net null). 401 and 403 both map to `denied`; cause unverified. Monthly Billing stays Unknown. A new read needs the owner to fix the credential (secret entry = ask first). No retry from the agent.

## Other live facts (owner-reported or historical, not re-verified this session)
- `infra.hypercoding.dev` serves the private dashboard from [`b796167`](https://github.com/kimdat546/infrastructure/commit/b796167b1f632718b09186ca26b09b922737adfe) (2026-12-18).
- Seven-day external trial pinned at [`8fb20c6`](https://github.com/kimdat546/infrastructure/commit/8fb20c647591d349268a4ca33f4db5db928f4570); current status unchecked. Retired by the live-data change: do not run it again.
- ThinkPad telemetry ingress and D1 live with no device keys; agent signing workflow prepared, never run.
- MCP: multi-client code and the new `infra-mcp-dev` Worker source (`apps/mcp`, Wasm `infra-mcp-edge`) are ready offline. Deployment, Access loopback/service-token configuration and `read_enabled` all wait on the owner. Docker runtime paused.
- MCP/Docker runtime paused. Repository is temporarily public: keep private observations and credentials out of Git.

## Next
1. Keep the `feat/dashboard-live-data` PR green; owner merges and deploys, then records the observed Workers analytics retention (N of 30 days) in PROJECT_STATE.md.
2. Owner decides on the 4 kept `phase-r/*` branches (all superseded; see CHANGELOG 2026-12-19).
3. Pick the next live step (M2 Billing, or a real M3 build), logging each action.

## Maintenance
Keep this file ≤ 60 lines with current state only; append history to CHANGELOG.md, current evidence to PROJECT_STATE.md, stable decisions to MEMORY.md.
