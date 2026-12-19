# Active session handoff — Infrastructure
**2026-12-19 ICT.** Read this first, then [AGENTS.md](AGENTS.md) (incl. *Chính sách tự động*), [ROADMAP.md](ROADMAP.md), [PROJECT_STATE.md](PROJECT_STATE.md). History: [CHANGELOG.md](CHANGELOG.md) and the [previous full handoff at `1299c4b`](https://github.com/kimdat546/infrastructure/blob/1299c4bf3368dbb12d47526db81ac728de37d5d2/SESSION_HANDOFF.md).

## Branches and PRs (observed via gh, 2026-12-19)
- PRs #1–#14 and #16–#18 are merged into `main` (incl. 7-day Access session #12, dashboard PWA #13, cleanup #14, deploy record #16, dashboard live data #17, telemetry v2 #18). `main` = `9c1f762`.
- `ops/deploy-round-2` → `main`: docs-only record of deploy round 2 below. Merge is owner-only.
- Remote branches: 55 merged/one-shot branches deleted 2026-12-19 (list + tip SHAs in CHANGELOG). Kept: `main`, `ops/billing-read-once` (evidence of run 50371587506; do not delete or push), `feat/*`, `cleanup/*`, and `phase-r/docker-rust-final-check`, `phase-r/mcp-policy-1`, `phase-r/mcp-policy-2`, `phase-r/private-static-1` (superseded, owner decides).

## Deploy round 2 · main 9c1f762 (2026-12-19 09:32 UTC, observed via API)
Owner "deploy đi" (15:46 ICT). Migration `0002` was applied to D1 `infra-machines` at 09:32:09 UTC: 4 tables + index, `mac` allowed, 0 rows before and after. Bookmark before: `00000003-00000000-00005146-4cb27651f4d4491122fd313fcc207988`. `infra-telemetry` **`4ea1244b-428f-4512-a63e-efff042b0f9a`** went live at 09:32:25 and `infra-dashboard` **`6266af44-b409-4b28-98f6-cec5f1a27896`** (live data, `HISTORY` unbound, DB untouched) at 09:32:28. Modules are byte-identical to the build. 14 anonymous paths, a forged cookie, a forged header and a POST all got 302 to Access. The receiver refused a schema 2 envelope with a bogus signature with 403. **Rollback:** dashboard `f675f850-06e3-4e24-b21b-717cdd38506c`, receiver `18ace541-0ec3-448b-a568-e810fbcd1f2f`, then `0002-rollback.sql` ([runbook](runbooks/MACHINE_TELEMETRY.md#current-deployment)). **Not observed:** the first live refresh, because no signed-in request has come in yet. Reason: the agent has no Access session. A local probe of the deployed `collectCloudflare` with the agent's OAuth token against the live API succeeded, with 30/30 days retained. Worker tokens and GitHub were not probed ([runbook](runbooks/PRIVATE_DASHBOARD.md#current-deployment)).

## Machines live (2026-12-19, branch `ops/machines-installed`, observed)
Telemetry v2 applied/deployed by the separate deploy session (receiver `4ea1244b`, dashboard `6266af44`, from `9c1f762`). This session: release key in GitHub env `agent-release`, signed release `agent-1`, `MAC_KEY`/`THINKPAD_KEY`/`THINKPAD_RELEASE` on `infra-telemetry` (now `89ab9b54`), Mac LaunchAgent loaded, ThinkPad installed with timer enabled. Both nodes in D1 `machine_status`. What/where/remove/revoke: [ThinkPad live status](runbooks/THINKPAD_PILOT.md#live-status-on-2026-12-19-installed-observed), [Mac](runbooks/MACHINE_TELEMETRY.md#macos-launchagent). Open: confirm the updater installed agent-1 (first hourly check ≈10:45 UTC: journal `installed`, state `active:1`); clear or replace `THINKPAD_RELEASE` before 2026-12-26; check Machines/Activity in an owner session. Telegram alerts on hold.

## M3 jobs (2026-12-19, PR #20 → `main`, not merged)
`infra job` dispatches the reviewed `m3-probe` workflow only, watches it to conclusion, cancels its own run at the deadline and keeps journal v2 in `.local/m3-journal`. Live runs: 50472252976, 50472503405 and 50472696156 succeeded, 50472288987 was cancelled at its deadline, all with 0 billable ms ([evidence](PROJECT_STATE.md#m3-jobs--minimal-real-dispatcher--2026-12-19-observed-via-api), [runbook](runbooks/M3_JOBS.md)). **[chờ chủ]** merge PR #20; after merge use `--ref main` and drop the PR branch from `allowed_refs`. Open M3 gaps: single-host journal, public logs.

## M5 release tool (2026-12-19, branch `feat/m5-release-tool` → `main`, PR open)
`infra release plan|apply|verify|rollback` ([runbook](runbooks/RELEASE.md)). The full live cycle ran on the staging Worker `infra-dashboard-staging` (no bindings, workers.dev off at rest), including a broken-candidate drill with automatic rollback. Evidence is in PROJECT_STATE.md. **[chờ chủ]:** merge; production use (`--allow-production`, separate approval); optional CI workflow + `CLOUDFLARE_DEPLOY_TOKEN` (Workers Scripts Edit only); keep or delete the staging Worker.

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
| M3 jobs | Dispatcher on `main`; `allowed_refs` = `main` only; run 50477245900 success, 0 billable ms | Private logs not met (public repo). |
| M6 placement | First real snapshot (provisional, ~55 min): [report](reports/m6/2026-12-19-placement.md); `infra placement report` | Re-run after ≥ 1 day of samples; branch `feat/m6-placement` → PR (owner merges). |

## M2 · live Billing check blocked (2026-12-19 ICT)
Owner-triggered [run 50371587506](https://github.com/kimdat546/infrastructure/actions/runs/50371587506) returned `denied` for `2026-12` (exit 2; scope, SKU count, zero-net null). 401 and 403 both map to `denied`; cause unverified. Monthly Billing stays Unknown. A new read needs the owner to fix the credential (secret entry = ask first). No retry from the agent.

## Other live facts (owner-reported or historical, not re-verified this session)
- `infra.hypercoding.dev` serves the private dashboard from `9c1f762` (version `6266af44`, 2026-12-19, observed via API). Access Session Duration 7 days, GitHub + OTP (owner-reported).
- Seven-day external trial pinned at [`8fb20c6`](https://github.com/kimdat546/infrastructure/commit/8fb20c647591d349268a4ca33f4db5db928f4570); retired by the live-data change: do not run it again.
- ThinkPad and Mac report live (see Machines live above); agent-release workflow ran once (build 1).
- MCP: multi-client code and the new `infra-mcp-dev` Worker source (`apps/mcp`, Wasm `infra-mcp-edge`) are ready offline. Deployment, Access loopback/service-token configuration and `read_enabled` all wait on the owner. Docker runtime paused.
- Repository is temporarily public: keep private observations and credentials out of Git.

## Next
1. **Deferred (owner decision 09:50 UTC):** no signed-in request has reached `infra-dashboard` since the deploy (analytics through 09:47 UTC), so the live data has no result or error code yet. Owner: open the dashboard signed in, in a desktop browser. Check *Provider inventory · Snapshot* (time < 1 h, real counts, Vercel Unknown, *N of 30 days*) and that `/api/v1/machines` and `/api/v1/machine-history` return 200. On *API unavailable*, read the fixed code ([runbook](runbooks/PRIVATE_DASHBOARD.md#current-deployment)). Record N in PROJECT_STATE.md.
2. Owner: export the 3 `observations` rows ([step 5](runbooks/PRIVATE_DASHBOARD.md#deploy-and-clean-up-owner-steps)), then decide whether to delete the `infra-dashboard-history` DB. That is data deletion, so the owner must confirm it.
3. Telemetry: the owner set `MAC_KEY`/`THINKPAD_KEY`/`THINKPAD_RELEASE` at 09:44–09:46 UTC (active receiver `89ab9b54`, same code). D1 has signed samples from `mac` and `thinkpad-e480`. Confirm the Machines page in a session.
4. Owner: review/merge `ops/deploy-round-2`. Decide on the 4 kept `phase-r/*` branches.

## Maintenance
Keep this file ≤ 60 lines with current state only; append history to CHANGELOG.md, current evidence to PROJECT_STATE.md, stable decisions to MEMORY.md.
