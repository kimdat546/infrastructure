# Infrastructure handoff

**Current handoff · 2026-12-25 ICT.** Dashboard v17 and telemetry v8 are in production; their rollback targets are v16 and v7, respectively. See the [version IDs, CI and rollout times](runbooks/RELEASE.md#current-releases) and the [signed-in dashboard check](runbooks/PRIVATE_DASHBOARD.md#current-deployment).
The remaining ThinkPad check is the [live response after build 2 expires](runbooks/THINKPAD_PILOT.md#receiver-release-and-offer-checkpoint): HTTP 200 was observed before expiry, not HTTP 204 after expiry.

**Historical · INFRA-48 · 2026-12-23 ICT.** Dashboard v15 (`504f9b14-f15c-4dce-80bc-f8578c7da8db`)
served 100% from `acd788d8` (#63/#64); apply 16:23:05, verify 16:23:50.
Rollback: v14 (`078f3acb-c2b3-4906-b1b2-bb3509634322`); staging: `24599855-08fd-4f14-800f-89bb4cfd184d`.
[MonoInfra's Access reread (~16:04 ICT) and signed-in checks](runbooks/PRIVATE_DASHBOARD.md#previous-504f9b14-deployment)
covered the five pages, four old links and GitHub Billing figures. Screenshot review and owner testing
were open at that checkpoint. The subscription count and Workers request comparisons remain unresolved.

[Vaultwarden installation](runbooks/VAULTWARDEN_BACKUP.md#installation-evidence-2026-12-23):
first backup and both restore drills passed. The first automatic timer run had not occurred at this checkpoint.

**INFRA-35:** See [VPS clock evidence](runbooks/VPS_TRACKING.md#offline-sender-spacing-prototype-infra-34) for v2 bracket fixtures and Linux smoke. INFRA-35-02 checks the final capture against all three earlier captures before saving it; the nine-case matrix covers a post-callback refusal with Pending and writer retained. No runtime wiring or journal recovery; calendar switch remains HOLD.

**INFRA-34:** Review the [VPS sender spacing experiment](runbooks/VPS_TRACKING.md#offline-sender-spacing-prototype-infra-34) with the native offline fixture command. Neither sender is wired; the #51 calendar gate stays HOLD.

**INFRA-32-02:** After integrating the fourth CI job, the M3 [GET-only preflight](runbooks/M3_JOBS.md) checks its exact name and runner label alongside the three existing jobs. Core-test stays paused. A review-branch push or PR run is not main evidence.

**INFRA-32:** Review the [isolated Linux timer CI job](runbooks/THINKPAD_PILOT.md#required-ci-verifier-for-both-linux-kits-infra-32) at the exact CI SHA. Both Git pairs and four negative controls require a provisioned stable systemd 257+ runner. No rollout or target evidence.

**INFRA-31:** On `1029bf7a`, [ThinkPad sample POST diagnostics](runbooks/THINKPAD_PILOT.md#sample-post-diagnostics-infra-31) add fixed, local failure labels only. Replay the offline updater tests; Linux covers the pilot journal/outbox boundary. No rollout or retrospective diagnosis.

**INFRA-30:** On `b5a9ba45`, replay [machine evidence v1](runbooks/M6_PLACEMENT.md#machine-evidence-v1-local-json) with `cargo test --locked --offline -p infra-finops-json --test placement_query`. No live validation, permission or schedule change.

**INFRA-29:** Source-only five-minute calendars for Mac/VPS on `3383ef7f`. Run `node --test scripts/mac-vps-cadence.test.ts` and `bash scripts/check_vps_agent.sh`. [Mac gates/rollback](runbooks/MACHINE_TELEMETRY.md#macos-launchagent) and [VPS gates/rollback](runbooks/VPS_TRACKING.md#verify-activation) remain; neither scheduler nor accepted rows were observed on a target.

**INFRA-28:** On `7cf502a8`, run `node --test scripts/thinkpad-timer.test.ts` (Node 24), now part of Edge validation. Check actual parser and 257+ verifier results separately from the fixture sweep. Before any rollout, follow the [ThinkPad runbook](runbooks/THINKPAD_PILOT.md); no host or schedule changed.

**INFRA-27:** On `9ae84e41`, [replay the fixture and read its local recovery alerts](runbooks/TELEMETRY_RECOVERY.md). Source, backup image and empty restore target are isolated; Mac Rust/toolchain QA remains separate from the SQLite replay. No live target, data, schedule or policy changed.

**INFRA-26:** [M5 release scope and recovery](runbooks/RELEASE.md#infra-26-release-scope-and-recovery-journal-v2-offline-change). Patch 01 on `783368de`: owner Mac QA reported 227/227 tests, Clippy and Wasm passed; formatting and incident-path corrections follow in patch 02 on `4c9785b3`. Patch 02's Rust toolchain QA is pending. Legacy plans cannot authorize writes. No real release, secret, account or private evidence was accessed.

**INFRA-25:** [Project read view](runbooks/SHARED_PLATFORM.md#infra-25-project-read-view) on main `7edadd2f`. Verify the signed fixture, project denial and Wasm gate on a machine with the locked toolchain. No real session, deployment, new grant or MCP activation.

**INFRA-24:** On #41, one [Mac recipe binding](runbooks/M3_MAC.md#infra-24-project-bound-receipts) connects new intents, the existing slot and typed terminal evidence. Replay mixed synthetic history on Mac; no real request, enrollment or deployment.

**INFRA-22:** On the #39 base, the [offline assessment](runbooks/SHARED_PLATFORM.md#infra-22-one-project-assessment-offline) covers one synthetic project/workload only. Review and replay on Mac; no allocation or live acceptance.

**INFRA-21:** start from #38 (`1f8d2a31`). See [shared platform contract](runbooks/SHARED_PLATFORM.md) for delivery order and ownership. Keep the dashboard, Access, three telemetry sources, updater, CI, read-only MCP and release path. No acceptance of placement or general multi-project execution from the historical evidence below.

**2026-12-20 ICT** · [Operating policy](AGENTS.md) · [Current evidence](PROJECT_STATE.md) · [Acceptance gates](ROADMAP.md) · [History](CHANGELOG.md)

> **M4 · VPS enrollment complete (2026-12-19).** The owner confirmed Mac, ThinkPad and one VPS on Machines (3/3). The [VPS timer](runbooks/VPS_TRACKING.md) runs every five minutes without an updater. Earlier references to a VPS installation block are historical. Keep only one sender on this host.

At this December 20 checkpoint, the dashboard was verified on `main` at `4fcf1bd88d26` (#28, #30 and #32). M1 accepted offline. Dashboard option A and telemetry v2 are deployed. The repository remains public. Keep private data out of Git and preserve the USD 0 incremental spend target.

## M3 · Sequential local requests, hosted jobs paused

2026-12-20 ICT · [#37](https://github.com/kimdat546/infrastructure/pull/37) merged at `ae45116d` with [green main CI](https://github.com/kimdat546/infrastructure/actions/runs/50598949850). The revised [Mac CLI](runbooks/M3_MAC.md) checked that tip against the approved `a33c7d4` inputs. All five historical results read back at 6/6. No new request or reservation. Preserve the original receipt, request directories and ledger. Verify both CI events on the review head. After integration, confirm main CI and the tracking ref independently, then repeat `status` and `check`. Do not advance the pin for unrelated merges. [GitHub M3](runbooks/M3_JOBS.md) remains paused. Leave v2/v3 and Billing untouched.

## ThinkPad (M4)

[Build 2 verified](runbooks/THINKPAD_PILOT.md#build-2-verified-on-2026-12-20) on 2026-12-20 ICT from `33238be`. Journal and D1 confirmed installation and acceptance. The timer is active, bootstrap 0 is retained and build 1 stays quarantined. Keep `high=2`. See the [receiver expiry checkpoint](runbooks/THINKPAD_PILOT.md#receiver-release-and-offer-checkpoint). Verify [retention](runbooks/MACHINE_TELEMETRY.md#retention-and-history) when records age out.

## Checklist

**Item 1 is historical and superseded in full.** Build 1 failed. Do not retry it or edit state. Use the [current M4 checkpoint](#thinkpad-m4) above for build 2 and the current expiry. Items 2–4 remain open.

1. **M4** · Confirm [ThinkPad](runbooks/THINKPAD_PILOT.md#live-status-on-2026-12-19-installed-observed) updated from bootstrap to signed `agent-1` via journal `installed` and state `active:1`. Review the offer before 2026-12-26 for replacement or owner-approved removal. Mac and ThinkPad samples already reach D1. Verify [retention](runbooks/MACHINE_TELEMETRY.md#retention-and-history) when records age out. VPS installation remains blocked.
2. **M2 and M5** · [Version 13](runbooks/PRIVATE_DASHBOARD.md#previous-7d789e10-deployment) passed M5 at 01:31:04 ICT on 2026-12-20 and served all traffic at that checkpoint. Ardia verified Activity and its audit log on navigation, Refresh and direct load. Overview v6, Machines, machine history and FinOps also passed. Observe a natural cold load and a newly issued session when available. Leave Access, active sessions and caches alone.
3. **Billing** · The separate GitHub Actions read returned `denied`; the signed-in dashboard usage checks do not establish that this path works. Preserve `ops/billing-read-once` unchanged. No retry pending [owner remediation](ROADMAP.md#m2-acceptance-checklist). Keep old observations private and obtain owner approval before deletion.
4. **M6** · Repeat the [provisional report](reports/m6/2026-12-19-placement.md) after at least one day and 288 samples per node. Review [remaining work](PROJECT_STATE.md#chưa-làm) before any placement decision.
