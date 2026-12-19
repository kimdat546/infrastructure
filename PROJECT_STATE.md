# Infrastructure — current state

**2026-12-19 ICT** · [Roadmap](ROADMAP.md) · [Next checks](SESSION_HANDOFF.md) · [Changelog](CHANGELOG.md) · [Detailed evidence at 9c3ee35](https://github.com/kimdat546/infrastructure/blob/9c3ee354f9e337d765e99bca5405ae0663fc6d50/PROJECT_STATE.md)

GitHub and Git show PRs #16–#23 merged through `9c3ee35`. #15 remains open. Live observations below come from the linked deployment records and report. They describe individual checks, not acceptance of the entire milestone.

| Area | Status | Next gate |
|---|---|---|
| M1 dashboard | Accepted offline. Eight routes tested and legacy JS retired. | Keep CI and browser checks passing. |
| M2 private MVP | Live verified for deployment and Access denials. PWA and option A shipped. | Confirm signed-in refresh and resolve GitHub Billing denial. |
| M3 jobs | Live verified for [main-only probe](runbooks/M3_JOBS.md), including success on [run 50477245900](https://github.com/kimdat546/infrastructure/actions/runs/50477245900). Earlier runs demonstrated deadline cancellation. | Public logs and single-host journal limit recovery and confidentiality. |
| M4 machines | Signed samples verified from Mac, ThinkPad and one VPS. Owner confirmed 3/3 on Machines. Retention tested offline. | Verify updater, Activity, recovery and pruning on real data. |
| M5 releases | Live verified on staging. Owner reports production use. | Verify authenticated production read. |
| M6 placement | First [live snapshot](reports/m6/2026-12-19-placement.md) and tested offline classifier. | Collect at least 288 samples per node over a full day, preferably seven days of data. Recommendations remain provisional. |

## Dashboard and Billing

[Deployment record](runbooks/PRIVATE_DASHBOARD.md#current-deployment) (#16–#19) documents `infra-dashboard` version `6266af44` from `9c1f762` behind Access. The Worker reads Cloudflare and GitHub via `CF_READ_TOKEN` and `GH_READ_TOKEN` with a one-hour cache. Anonymous and forged requests redirected to Access. A local Cloudflare probe used different credentials. Worker permissions and actual history coverage remain unverified until an owner session refreshes the snapshot. Observed through 13:39 UTC (analytics + tail): one signed-in request only, `/_app/version.json` → 200 at 10:27 UTC (the Access session is accepted). No `/api` call came in, so there is no refresh result or error code.

[GitHub Billing run 50371587506](https://github.com/kimdat546/infrastructure/actions/runs/50371587506) returned `denied`. Cause and monthly cost remain unknown. The daily trial ended, `HISTORY` is unbound and the old database was retained. Agent inbox was dropped.

## Machine telemetry and VPS enrollment

**Owner confirmation, 2026-12-19.** Machines shows all three nodes (3/3). The owner confirmed that both entries in the [earlier placement report](reports/m6/2026-12-19-placement.md) refer to the same VPS. The installation status in the migration record below predates enrollment.

**Observed via systemd and Cloudflare API, 2026-12-19.** The [dedicated VPS timer](runbooks/VPS_TRACKING.md) runs the Rust agent from `d1f0221`. Registration added only `VPS_KEY`. The receiver module digest, runtime and prior binding metadata were unchanged. D1 accepted two consecutive signed schema 2 samples about five minutes apart. Mac and ThinkPad continued reporting.

### Earlier rollout records

[Migration 0002 and receiver](runbooks/MACHINE_TELEMETRY.md#current-deployment) (#19, #21) went live on D1 `infra-machines` and `infra-telemetry`. Receiver version `89ab9b54` includes device bindings. The Mac LaunchAgent and [ThinkPad systemd timer](runbooks/THINKPAD_PILOT.md#live-status-on-2026-12-19-installed-observed) send schema 2 every five minutes. D1 holds latest readings in `machine_status` and history in `machine_metrics`. Neither VPS has an agent. The [placement report](reports/m6/2026-12-19-placement.md) records insufficient RAM on `azdigi` and an SSH timeout on `dst`.

## Releases

[PR #22](https://github.com/kimdat546/infrastructure/pull/22) documents the successful staging cycle at `a1e04ae`, including automatic and manual rollback after earlier failures were fixed. The owner confirmed production use of [infra release](runbooks/RELEASE.md) on 2026-12-19. The production run revision and recovery result are unverified in Git.

## Chưa làm

Telegram alerts are deferred. P7 backup and restore drills remain open. Vercel and Docker quotas and costs remain unverified. MCP multi-client rollout and Docker execution are paused. The repository is public (GitHub, 2026-12-19). Keep private evidence out of Git.
