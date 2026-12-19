# Infrastructure — current state

**2026-12-20 ICT** · [Roadmap](ROADMAP.md) · [Next checks](SESSION_HANDOFF.md) · [Changelog](CHANGELOG.md) · [Detailed evidence at 9c3ee35](https://github.com/kimdat546/infrastructure/blob/9c3ee354f9e337d765e99bca5405ae0663fc6d50/PROJECT_STATE.md)

GitHub and Git confirm #33 and #34 on `main` at `8fe968b643fb` and Dashboard PRs #28, #30 and #32 on `main` at `4fcf1bd88d26`. #15 remains open. Live observations below come from the linked deployment records and report. They describe individual checks, not acceptance of the entire milestone.

| Area | Status | Next gate |
|---|---|---|
| M1 dashboard | Accepted offline. Eight routes tested and legacy JS retired. | Keep CI and browser checks passing. |
| M2 private MVP | Signed-in Overview v6, Refresh and Activity verified. Access guards all 20 tested paths. | GitHub Billing remains unresolved. |
| M3 jobs | [Earlier probe](runbooks/M3_JOBS.md) verified live. Both tasks paused in #35. | Public logs and single-host ownership. Recovery tested offline. |
| M4 machines | Signed samples verified from Mac, ThinkPad and one VPS. Owner confirmed 3/3 on Machines. Retention tested offline. | Verify updater, recovery and pruning on real data. |
| M5 releases | Staging verified. Dashboard production apply and verify passed. | Observe a newly issued session and a natural cold load. |
| M6 placement | First [live snapshot](reports/m6/2026-12-19-placement.md) and tested offline classifier. | Collect at least 288 samples per node over a full day, preferably seven days of data. Recommendations remain provisional. |

## M3 development jobs

**2026-12-20 ICT, GitHub REST.** [Main CI 50525773464](https://github.com/kimdat546/infrastructure/actions/runs/50525773464) passed Rust, Dashboard and Edge on `8fe968b643fb48fd056539fb7ba93f48c9205aab`. All six probe runs were terminal on attempt one. [50477245900](https://github.com/kimdat546/infrastructure/actions/runs/50477245900) succeeded on main, with 0 billable ms and no artifacts. [50472288987](https://github.com/kimdat546/infrastructure/actions/runs/50472288987) was cancelled before main-only cutover.

**[PR #35](https://github.com/kimdat546/infrastructure/pull/35), code through `d8d49d7`.** Both GET-only checks against `8fe968b` reported the pause, older main workflow and policy pins, public logs and unavailable journal. REST capacity was sufficient. Monthly allowance and candidate cost at that revision remain unknown. No new M3 job ran. The shared job condition blocks runner allocation in the proposed workflow, including for the old probe. This was checked offline only. The fixed core tests passed locally. Simulated HTTP covered late completion, API failure, lost receipts, restart, cancellation and skipped workflows or jobs. [Open criteria](ROADMAP.md#m3-acceptance-checklist).

## Dashboard and Billing

[Dashboard production](runbooks/PRIVATE_DASHBOARD.md#current-deployment) runs `7d789e10` at 100% from `4fcf1bd88d26`. On 2026-12-20 ICT an existing Ardia session verified the Activity reading and audit log after internal navigation, Refresh and direct page load. The reading matched the snapshot time with no secondary Activity request. Overview v6, Refresh, Machines, machine history and FinOps passed.

**Activity investigation, 2026-12-20 ICT.** In a local test without a service worker, Ardia blocked `/api/v1/activity` before it reached the server (`ERR_BLOCKED_BY_CLIENT`). This reproduced with the UI rebuilt from `9c1f762` and the deployed `aed36c89e571` assets. Chromium reached the same endpoint. Simulating the block with the shipped service worker reproduced the production symptoms. The exact blocking rule remains unknown. The released UI reads these metrics from the validated v4–v6 Dashboard snapshot. The fix passed local and production checks.

On 2026-12-19 the owner reported an initial Overview error followed by successful signed-in reads. Cloudflare HTTP analytics recorded dashboard API successes. Worker analytics around the snapshot show a successful invocation longer than the UI's five-second limit. The two aggregates have no shared request identifier or browser abort trace. Local Chromium reproduced the timeout with a slow mock provider. Chromium and workerd confirmed the source fix. The production check did not establish a cold cache or the cause of the original incident.

On 2026-12-20 ICT, Mono reported one owner-only Allow policy inheriting **1 month** from the Dashboard application, One-time PIN only and Accept all providers off. At 00:38 ICT a [read-only application check](runbooks/PRIVATE_DASHBOARD.md#dashboard-read-session) confirmed `session_duration` = `730h` (2,628,000 seconds). An existing owner session passed a protected read. A fresh 730-hour sign-in remains untested and the owner binding was not compared directly. No Zero Trust changes.

[GitHub Billing run 50371587506](https://github.com/kimdat546/infrastructure/actions/runs/50371587506) returned `denied`. Cause and monthly cost remain unknown. The daily trial ended, `HISTORY` is unbound and the old database was retained. Agent inbox was dropped.

## Machine telemetry and VPS enrollment

**ThinkPad, 2026-12-20 ICT (systemd, Wrangler and D1).** [Build 2](runbooks/THINKPAD_PILOT.md#build-2-verified-on-2026-12-20) from `33238be` installed at 01:09:30 and logged acceptance at 01:36:04. The timer remained active. All three devices sent schema 2 samples after the binding-only change to receiver v7 `0e42207b`. The receiver module matched v6 byte for byte. Bootstrap 0 and the prior updater are retained. Live rollback remains untested.

**Owner confirmation, 2026-12-19.** Machines shows all three nodes (3/3). The owner confirmed that both entries in the [earlier placement report](reports/m6/2026-12-19-placement.md) refer to the same VPS. The installation status in the migration record below predates enrollment.

**Observed via systemd and Cloudflare API, 2026-12-19.** The [dedicated VPS timer](runbooks/VPS_TRACKING.md) runs the Rust agent from `d1f0221`. Registration added only `VPS_KEY`. The receiver module digest, runtime and prior binding metadata were unchanged. D1 accepted two consecutive signed schema 2 samples about five minutes apart. Mac and ThinkPad continued reporting.

### Earlier rollout records

**ThinkPad, 2026-12-19 (SSH, systemd and D1).** [Diagnostic updater and rollback](runbooks/THINKPAD_PILOT.md#quarantine-and-diagnostic-updater--2026-12-19) from `d1f0221` verified. A signed sample from bootstrap reached status and history after replacement. Build 1 remains quarantined. An isolated probe reproduced exit 126 on the service's non-executable state mount. Identical authenticated bytes passed in PrivateTmp. This led to the PrivateTmp fix verified on 2026-12-20.

[Migration 0002 and receiver](runbooks/MACHINE_TELEMETRY.md#current-deployment) (#19, #21) went live on D1 `infra-machines` and `infra-telemetry`. Receiver version `89ab9b54` includes device bindings. The Mac LaunchAgent and [ThinkPad systemd timer](runbooks/THINKPAD_PILOT.md#live-status-on-2026-12-19-installed-observed) send schema 2 every five minutes. D1 holds latest readings in `machine_status` and history in `machine_metrics`. Neither VPS has an agent. The [placement report](reports/m6/2026-12-19-placement.md) records insufficient RAM on `azdigi` and an SSH timeout on `dst`.

## Releases

[PR #22](https://github.com/kimdat546/infrastructure/pull/22) documents the staging cycle. On 2026-12-20 ICT the production plan on `33238be` was superseded without applying it. After [main CI](https://github.com/kimdat546/infrastructure/actions/runs/50519851718) passed on `aed36c89e571`, a fresh plan verified `6266af44` as the rollback target. M5 released and verified `68b9b121` from the Mac with Wrangler OAuth. After [CI for #32 on main](https://github.com/kimdat546/infrastructure/actions/runs/50523379894) passed, a fresh M5 plan verified that version as the rollback target for the Activity release. Apply and verify passed for `7d789e10`. No rollback occurred.

## Chưa làm

Telegram alerts are deferred. P7 backup and restore drills remain open. Vercel and Docker quotas and costs remain unverified. MCP multi-client rollout and Docker execution are paused. The repository is public (GitHub, 2026-12-19). Keep private evidence out of Git.
