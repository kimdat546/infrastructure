# Infrastructure — current state

**Production · 2026-12-25 ICT:** dashboard v17 (rollback v16); telemetry v8 (rollback v7).
The [release record](runbooks/RELEASE.md#current-releases) gives the exact versions and verification times.
The [signed-in dashboard check](runbooks/PRIVATE_DASHBOARD.md#current-deployment) confirmed the backup timestamp;
the [live HTTP 204 check after ThinkPad build 2 expires](runbooks/THINKPAD_PILOT.md#receiver-release-and-offer-checkpoint) is pending.

**INFRA-35:** The offline VPS guard now compares bounded clock brackets instead of exact nanosecond deltas. Completion must agree with each prior capture before it can be saved. Monotonic lower bounds alone can prove spacing; deployment assumptions remain unverified.

**INFRA-34:** Native fixture-only VPS spacing guard. No durable sender journal is provisioned by the VPS unit; no runtime integration, rollout or recovery approval.

**INFRA-32-02:** Owner reports four green jobs on both the push and draft PR #50, including systemd 259 on the timer job. This is not a main push receipt. The offline M3 compatibility change requires all four jobs; no M3 dispatch or target verification.

**INFRA-32:** Proposed standard Ubuntu 26.04 CI verification of both Linux timer pairs with real executables. No hosted job or target validation is claimed by the source change.

**INFRA-31:** Source-only ThinkPad sample delivery diagnostics. Existing audit transitions and hourly summaries are unchanged; no field evidence from a running updater.

**INFRA-30:** Local Rust placement export describes M6 machine observations for an external adviser; it does not rank, reserve, certify costs or authorize a workload.

**INFRA-29:** Mac local minute anchors and VPS UTC calendar are offline candidates only. VPS requires recognized stable 257+ versions of both running manager and parser. Timing simulations do not establish host behavior or placement eligibility.

**INFRA-28:** Edge validation includes the [offline ThinkPad unit/SQL checks](runbooks/THINKPAD_PILOT.md). Calendar parsing and 257+ file verification are separate from static contract tests. Target manager, effective units and rollout remain unverified.

**INFRA-27:** [Telemetry recovery](runbooks/TELEMETRY_RECOVERY.md) covers a synthetic SQLite image and local alert projection only. There is no production backup or delivery evidence.

**INFRA-26:** M5 v2 adds a target-scoped staging gate, deployment-generation checks and non-overwriting local evidence. This is source and fake-test coverage, not a live rollout or verification. The last observed production state below is unchanged.

**INFRA-25:** One scoped Rust view of a dated public inventory row is wired to native CLI/API and an in-process MCP profile. Fixture replay, historical inventory and live health are distinct. No live acceptance or change to deployed Access/MCP.

**INFRA-24:** The Mac CLI now distinguishes project-bound receipts from historical unbound results, including old parity passes on the same pin. This is an offline code change, not evidence that a new job ran.

**INFRA-22:** The [one-project CLI assessment](runbooks/SHARED_PLATFORM.md#infra-22-one-project-assessment-offline) is implemented for synthetic replay and unattested-input diagnostics. No verified real-source binding, execution or deployment.

**INFRA-21 baseline:** #38 at `1f8d2a31` is the source reviewed for the shared-platform plan. The [capability table](runbooks/SHARED_PLATFORM.md) distinguishes observed components from proposed project interfaces. This source review made no live verification.

### Milestone snapshot before the December 23 dashboard release

**2026-12-20 ICT** · [Roadmap](ROADMAP.md) · [Next checks](SESSION_HANDOFF.md) · [Changelog](CHANGELOG.md) · [Detailed evidence at 9c3ee35](https://github.com/kimdat546/infrastructure/blob/9c3ee354f9e337d765e99bca5405ae0663fc6d50/PROJECT_STATE.md)

GitHub and Git confirm #33 through #37 on `main` at `ae45116d45c4` and Dashboard PRs #28, #30 and #32 on `main` at `4fcf1bd88d26`. #15 remains open. Live observations below come from the linked deployment records and report. They describe individual checks, not acceptance of the entire milestone.

| Area | Status | Next gate |
|---|---|---|
| M1 dashboard | Accepted offline. Eight routes tested and legacy JS retired. | Keep CI and browser checks passing. |
| M2 private MVP | Signed-in Overview v6, Refresh and Activity verified. Access guards all 20 tested paths. | GitHub Billing remains unresolved. |
| M3 jobs | [GitHub](runbooks/M3_JOBS.md) paused. Four new [Mac builds](runbooks/M3_MAC.md) passed. | Private hosted logs, exclusive reservations and same-job live proof. |
| M4 machines | Signed samples verified from Mac, ThinkPad and one VPS. Owner confirmed 3/3 on Machines. Retention tested offline. | Verify updater, recovery and pruning on real data. |
| M5 releases | Staging verified. Dashboard production apply and verify passed. | Observe a newly issued session and a natural cold load. |
| M6 placement | First [live snapshot](reports/m6/2026-12-19-placement.md) and tested offline classifier. | Collect at least 288 samples per node over a full day, preferably seven days of data. Recommendations remain provisional. |

## M3 development jobs

**2026-12-20 ICT, GitHub REST.** [#35](https://github.com/kimdat546/infrastructure/pull/35) merged at `9e24fcef89df0bb914ebfe2f2ea0f137faa256e6`. [Main push CI 50589975783](https://github.com/kimdat546/infrastructure/actions/runs/50589975783) passed Rust, Dashboard and Edge on attempt one. The GET-only checks for both tasks matched main workflow and policy digests and returned 2 with `workflow_execution_paused`, `public_actions_logs` and `journal_unavailable`. Public standard compute qualified for the zero incremental provider estimate. Monthly Billing remains unknown. No dispatch. All six historical probe runs were terminal on attempt one, most recently [50477245900](https://github.com/kimdat546/infrastructure/actions/runs/50477245900).

**2026-12-20 ICT, [Mac requests](runbooks/M3_MAC.md).** [#36](https://github.com/kimdat546/infrastructure/pull/36) merged at `a33c7d46f6fe4c2e3213b2c6f77626edcb93e670`. [Main CI](https://github.com/kimdat546/infrastructure/actions/runs/50594357870) passed all three jobs. Four new real requests on the same four verified blobs passed 6/6 each. CLI `7c37aa4` verified the last two, including readback after publication. Separate processes recovered all receipts and rejected duplicate IDs. The original #36 evidence remained unchanged. Timeout, cancellation and supervisor loss used disposable processes. Damaged history used synthetic fixtures. [Hosted criteria](ROADMAP.md#m3-acceptance-checklist) remain open.

**2026-12-20 ICT, GitHub REST and trusted Mac.** [#37](https://github.com/kimdat546/infrastructure/pull/37) merged at `ae45116d45c46636de146e374f6259aca7725e19`. [Push CI 50598949850](https://github.com/kimdat546/infrastructure/actions/runs/50598949850) passed all three jobs. The revised CLI checked the updated local tracking ref against the four fixed inputs from `a33c7d4` and verified the toolchain and both sandbox profiles. All five earlier results were readable. The ledger remained at 4/64 with no active job. Pin changes, replay and failures used isolated fixtures.

## Dashboard and Billing

**Historical, 2026-12-23 ICT, MonoInfra.** [Production v15](runbooks/PRIVATE_DASHBOARD.md#previous-504f9b14-deployment)
(`504f9b14-f15c-4dce-80bc-f8578c7da8db`, `acd788d8`, #63/#64) served 100%.
Apply 16:23:05; verify 16:23:50. Staging `24599855-08fd-4f14-800f-89bb4cfd184d`;
rollback v14 (`078f3acb-c2b3-4906-b1b2-bb3509634322`). MonoInfra re-read Access against the checklist
at about 16:04 ICT and confirmed data on all five pages, all four legacy redirects
and visible GitHub Billing amounts after sign-in. No visual review or owner test was recorded at that checkpoint.

**Previous, 2026-12-23 ICT, owner-reported.** [Production v14](runbooks/PRIVATE_DASHBOARD.md#previous-078f3acb-deployment)
(`078f3acb-c2b3-4906-b1b2-bb3509634322`, [#61](https://github.com/kimdat546/infrastructure/pull/61), `43f6aff`) served 100%.
The signed-in dashboard showed USD 7.89 gross and USD 0 net for GitHub December usage, 1,240,495 D1 rows read
for December 16–22 (matching direct Cloudflare GraphQL), and 3/3 fresh machines. The dashboard's five
Cloudflare subscriptions versus six on the Billing page remain unexplained. Workers requests were not separately reconciled.

[Version 13](runbooks/PRIVATE_DASHBOARD.md#previous-7d789e10-deployment) ran `7d789e10` at 100% from `4fcf1bd88d26`. On 2026-12-20 ICT an existing Ardia session verified the Activity reading and audit log after internal navigation, Refresh and direct page load. The reading matched the snapshot time with no secondary Activity request. Overview v6, Refresh, Machines, machine history and FinOps passed.

**Activity investigation, 2026-12-20 ICT.** In a local test without a service worker, Ardia blocked `/api/v1/activity` before it reached the server (`ERR_BLOCKED_BY_CLIENT`). This reproduced with the UI rebuilt from `9c1f762` and the deployed `aed36c89e571` assets. Chromium reached the same endpoint. Simulating the block with the shipped service worker reproduced the production symptoms. The exact blocking rule remains unknown. The released UI reads these metrics from the validated v4–v6 Dashboard snapshot. The fix passed local and production checks.

On 2026-12-19 the owner reported an initial Overview error followed by successful signed-in reads. Cloudflare HTTP analytics recorded dashboard API successes. Worker analytics around the snapshot show a successful invocation longer than the UI's five-second limit. The two aggregates have no shared request identifier or browser abort trace. Local Chromium reproduced the timeout with a slow mock provider. Chromium and workerd confirmed the source fix. The production check did not establish a cold cache or the cause of the original incident.

On 2026-12-20 ICT, Mono reported one owner-only Allow policy inheriting **1 month** from the Dashboard application, One-time PIN only and Accept all providers off. At 00:38 ICT a [read-only application check](runbooks/PRIVATE_DASHBOARD.md#dashboard-read-session) confirmed `session_duration` = `730h` (2,628,000 seconds). An existing owner session passed a protected read. A fresh 730-hour sign-in remains untested and the owner binding was not compared directly. No Zero Trust changes.

[GitHub Billing run 50371587506](https://github.com/kimdat546/infrastructure/actions/runs/50371587506) returned `denied`. The cause remains unknown. That separate Actions run did not establish monthly cost; the December 23 dashboard read above is a different source. The daily trial ended, `HISTORY` is unbound and the old database was retained. Agent inbox was dropped.

## Machine telemetry and VPS enrollment

**ThinkPad, 2026-12-20 ICT (systemd, Wrangler and D1).** [Build 2](runbooks/THINKPAD_PILOT.md#build-2-verified-on-2026-12-20) from `33238be` installed at 01:09:30 and logged acceptance at 01:36:04. The timer remained active. All three devices sent schema 2 samples after the binding-only change to receiver v7 `0e42207b`. The receiver module matched v6 byte for byte. Bootstrap 0 and the prior updater are retained. Live rollback remains untested.

**Owner confirmation, 2026-12-19.** Machines shows all three nodes (3/3). The owner confirmed that both entries in the [earlier placement report](reports/m6/2026-12-19-placement.md) refer to the same VPS. The installation status in the migration record below predates enrollment.

**Observed via systemd and Cloudflare API, 2026-12-19.** The [dedicated VPS timer](runbooks/VPS_TRACKING.md) runs the Rust agent from `d1f0221`. Registration added only `VPS_KEY`. The receiver module digest, runtime and prior binding metadata were unchanged. D1 accepted two consecutive signed schema 2 samples about five minutes apart. Mac and ThinkPad continued reporting.

### Earlier rollout records

**ThinkPad, 2026-12-19 (SSH, systemd and D1).** [Diagnostic updater and rollback](runbooks/THINKPAD_PILOT.md#quarantine-and-diagnostic-updater--2026-12-19) from `d1f0221` verified. A signed sample from bootstrap reached status and history after replacement. Build 1 remains quarantined. An isolated probe reproduced exit 126 on the service's non-executable state mount. Identical authenticated bytes passed in PrivateTmp. This led to the PrivateTmp fix verified on 2026-12-20.

[Migration 0002 and receiver](runbooks/MACHINE_TELEMETRY.md#current-deployment) (#19, #21) went live on D1 `infra-machines` and `infra-telemetry`. Receiver version `89ab9b54` includes device bindings. The Mac LaunchAgent and [ThinkPad systemd timer](runbooks/THINKPAD_PILOT.md#live-status-on-2026-12-19-installed-observed) send schema 2 every five minutes. D1 holds latest readings in `machine_status` and history in `machine_metrics`. Neither VPS has an agent. The [placement report](reports/m6/2026-12-19-placement.md) records insufficient RAM on `azdigi` and an SSH timeout on `dst`.

## Releases

For production versions and rollback targets, see the [release record](runbooks/RELEASE.md#current-releases). The releases below are historical.

[PR #22](https://github.com/kimdat546/infrastructure/pull/22) documents the staging cycle. On 2026-12-20 ICT the production plan on `33238be` was superseded without applying it. After [main CI](https://github.com/kimdat546/infrastructure/actions/runs/50519851718) passed on `aed36c89e571`, a fresh plan verified `6266af44` as the rollback target. M5 released and verified `68b9b121` from the Mac with Wrangler OAuth. After [CI for #32 on main](https://github.com/kimdat546/infrastructure/actions/runs/50523379894) passed, a fresh M5 plan verified that version as the rollback target for the Activity release. Apply and verify passed for `7d789e10`. No rollback occurred.

## Chưa làm

Telegram alerts are deferred. P7 production backup and restore drills remain open. Vercel and Docker quotas and costs remain unverified. MCP multi-client rollout and Docker execution are paused. The repository is public (GitHub, 2026-12-19). Keep private evidence out of Git.
