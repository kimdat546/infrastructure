# Active session handoff — Infrastructure
**2026-12-19 ICT.** Read this first, then [AGENTS.md](AGENTS.md) (incl. *Chính sách tự động*), [ROADMAP.md](ROADMAP.md), [PROJECT_STATE.md](PROJECT_STATE.md). History: [CHANGELOG.md](CHANGELOG.md) and the [previous full handoff at `1299c4b`](https://github.com/kimdat546/infrastructure/blob/1299c4bf3368dbb12d47526db81ac728de37d5d2/SESSION_HANDOFF.md).

## Branches and PRs (observed via gh, 2026-12-19)
- [PR #3](https://github.com/kimdat546/infrastructure/pull/3) `review/m2-synthetic-bridge` → `main`: M1–M6 offline evidence; head `1299c4b` before PR #4.
- [PR #4](https://github.com/kimdat546/infrastructure/pull/4) `ci/pr-checks` → `review/m2-synthetic-bridge`: secret-free CI, billing workflow removal, automation policy, this handoff.
- `access/github-idp` → `ci/pr-checks`: operator Access check accepts OTP and/or GitHub IdPs; runbook owner steps for GitHub + passkey login. No Cloudflare change. Move the operator pin past `8fb20c6` before the owner ticks GitHub on the app.
- PR `mcp/multi-client` → `ci/pr-checks`: MCP multi-client support (offline, not deployed). Owner-pending Access steps are in [runbooks/MCP_MULTI_CLIENT.md](runbooks/MCP_MULTI_CLIENT.md).
- Agent inbox (PR #8, merged to `main` via PR #9) is **dropped** by owner decision 2026-12-19; branch `cleanup/remove-agent-inbox` removes the code. Nothing was deployed or applied to D1.
- `feat/access-session-7d` → `main`: dashboard Worker accepts Access assertions up to 7 days, plus the `requireFreshAuth` (5 min) helper for future writes. Source only. [chờ chủ] Deploy first, then set the Access Session Duration to 7 days ([runbook](runbooks/PRIVATE_DASHBOARD.md#access-session-length-7-days-with-fresh-re-auth-for-writes)).
- PR `feat/dashboard-pwa` → `main`: dashboard installable as a PWA (manifest, generated icons, iOS meta, safe-area, Access-safe service worker, offline page, update prompt, Worker/`infra-api` headers, Playwright `e2e/pwa.spec.ts`). Source only, not deployed. Owner steps (install, optional Access bypass fallback, session length) are in [runbooks/PRIVATE_DASHBOARD.md#install-as-an-app-pwa](runbooks/PRIVATE_DASHBOARD.md#install-as-an-app-pwa).
- `ops/billing-read-once` is kept unchanged (evidence of run 50371587506); do not delete or push to it.

## Telemetry history/retention (2026-12-19, branch `telemetry/history-retention` → `ci/pr-checks`, [PR #7](https://github.com/kimdat546/infrastructure/pull/7))
Owner decision: samples 30 d, audit 90 d, auto-delete, no cron (5/5 free cron triggers used). Receiver appends `sample_history` per accepted sample and prunes ≤ hourly via `ctx.waitUntil` (≤500 rows/table/run). Read-only `/api/v1/machine-history` added; no UI yet. `validate_edge.sh` passed on Mac. **Not done:** apply `history.sql` + `retention-meta.sql` to live D1 *before* deploying the receiver (see runbooks/MACHINE_TELEMETRY.md#retention-and-history).

## Operating policy
Owner automation policy (2026-12-19) replaces the separate approval gates: the agent proceeds with code, tests, pushes, PRs, CI, deploys with automatic rollback and free-tier jobs, then logs and reports. Ask first only for real spend / plan upgrade / exceeding free tier, data deletion, internet exposure, new secrets or account connections, and merges to `main`. Goal: reuse existing resources, no added cost.

## CI (current)
- `.github/workflows/ci.yml`: `pull_request` + `push` on `main`, `review/**`, `mono/**`, `ci/**`; `contents: read`, no secrets, SHA-pinned actions, per-ref cancel-in-progress.
- Jobs: **rust** (fmt, clippy `-D warnings`, `cargo test --workspace`, `infra inventory validate`, `infra-edge` Wasm release build), **dashboard** (demo fixture, `npm ci`, check, build, Playwright Chromium), **edge** (`scripts/validate_edge.sh` with the locked Miniflare 3 runner in `tools/edge-qa-runner`).
- `inventory validate` accepts only SHA-pinned `agent-release.yml` and `ci.yml`; any edit to `ci.yml` must update `CI_WORKFLOW_SHA256` in `crates/infra-finops-json/src/inventory.rs`.
- `billing-read-once.yml` removed so merging cannot leave a re-runnable secret-holding workflow; its content stays in git history.

## Milestones (offline evidence accepted; live work not done)
| Milestone | Accepted offline | Next live step (under automation policy) |
|---|---|---|
| M1 dashboard | Eight synthetic routes; legacy JS retired | — |
| M2 private MVP | Rust fixture → signed Workerd/Wasm → private browser | Real Billing read is blocked on owner credential remediation (needs secret entry → ask owner). Direct private release: [plan at `1299c4b`](https://github.com/kimdat546/infrastructure/blob/1299c4bf3368dbb12d47526db81ac728de37d5d2/SESSION_HANDOFF.md#m2-direct-private-release-plan-not-executed). |
| M3 orchestration | Job review, receipts, reconciliation fixture | One bounded non-production job within free quota. |
| M4 private health | Capacity + separate Dify/AdGuard fail-closed fixtures | One read-only check on an existing evidence path; no direct Dify/AdGuard probes. |
| M5 release evidence | Artifact pins, post-check/reversion fixtures | Isolated staging with automatic rollback. |
| M6 placement | One synthetic proposal | Measured evidence and one placement pilot within free tier. |

## M2 · live Billing check blocked (2026-12-19 ICT)
Owner-triggered [run 50371587506](https://github.com/kimdat546/infrastructure/actions/runs/50371587506) returned `denied` for `2026-12` (exit 2; scope, SKU count, zero-net null). 401 and 403 both map to `denied`; cause unverified. Monthly Billing stays Unknown. A new read needs the owner to fix the credential (secret entry = ask first). No retry from the agent.

## Other live facts (owner-reported or historical, not re-verified this session)
- `infra.hypercoding.dev` serves the private dashboard from [`b796167`](https://github.com/kimdat546/infrastructure/commit/b796167b1f632718b09186ca26b09b922737adfe) (2026-12-18).
- Seven-day external trial pinned at [`8fb20c6`](https://github.com/kimdat546/infrastructure/commit/8fb20c647591d349268a4ca33f4db5db928f4570); current status unchecked.
- ThinkPad telemetry ingress and D1 live with no device keys; agent signing workflow prepared, never run.
- MCP: multi-client code and the new `infra-mcp-dev` Worker source (`apps/mcp`, Wasm `infra-mcp-edge`) are ready offline. Deployment, Access loopback/service-token configuration and `read_enabled` all wait on the owner. Docker runtime paused.
- MCP/Docker runtime paused. Repository is temporarily public: keep private observations and credentials out of Git.

## Next
1. Keep PR #4 CI green; owner reviews/merges PR #4 into PR #3 branch (merge to `main` stays owner-only).
2. Optional: fix macOS-only clippy dead-code warnings in `crates/infra-native/src/bin/infra-agent.rs` (Linux CI is clean).
3. Pick the next live step from the table above, logging each action.

## Maintenance
Keep this file ≤ 60 lines with current state only; append history to CHANGELOG.md, current evidence to PROJECT_STATE.md, stable decisions to MEMORY.md.
