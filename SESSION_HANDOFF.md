# Infrastructure handoff

**2026-12-20 ICT** · [Operating policy](AGENTS.md) · [Current evidence](PROJECT_STATE.md) · [Acceptance gates](ROADMAP.md) · [History](CHANGELOG.md)

> **M4 · VPS enrollment complete (2026-12-19).** The owner confirmed Mac, ThinkPad and one VPS on Machines (3/3). The [VPS timer](runbooks/VPS_TRACKING.md) runs every five minutes without an updater. Earlier references to a VPS installation block are historical. Keep only one sender on this host.

Dashboard verified on `main` at `4fcf1bd88d26` (#28, #30 and #32). M1 accepted offline. Dashboard option A and telemetry v2 are deployed. The [M3 probe](runbooks/M3_JOBS.md) is restricted to main. The repository remains public. Keep private data out of Git and preserve the USD 0 incremental spend target.

## M3 · review only

2026-12-20 ICT · [PR #35](https://github.com/kimdat546/infrastructure/pull/35) from `8fe968b` (#33 and #34). [Main CI](https://github.com/kimdat546/infrastructure/actions/runs/50525773464) and the previous [probe](https://github.com/kimdat546/infrastructure/actions/runs/50477245900) were checked via GitHub. [Core test and receipt recovery](runbooks/M3_JOBS.md) passed offline through `e5c3380`, including the lock regression. Check CI on the current PR head. GET-only preflight correctly blocked. No new M3 dispatch. After owner integration check the exact main CI and run `infra job check m3-core-test --ref main`. Public Actions logs still prevent launch. Keep visibility and Billing unchanged. Preserve any prior journal.

## ThinkPad (M4)

[Build 2 verified](runbooks/THINKPAD_PILOT.md#build-2-verified-on-2026-12-20) on 2026-12-20 ICT from `33238be`. Journal and D1 confirmed installation and acceptance. The timer is active, bootstrap 0 is retained and build 1 stays quarantined. Keep `high=2`. Review the current offer before 2026-12-27 00:12:55 ICT. Verify [retention](runbooks/MACHINE_TELEMETRY.md#retention-and-history) when records age out.

## Checklist

**Item 1 is historical and superseded in full.** Build 1 failed. Do not retry it or edit state. Use the [current M4 checkpoint](#thinkpad-m4) above for build 2 and the current expiry. Items 2–4 remain open.

1. **M4** · Confirm [ThinkPad](runbooks/THINKPAD_PILOT.md#live-status-on-2026-12-19-installed-observed) updated from bootstrap to signed `agent-1` via journal `installed` and state `active:1`. Review the offer before 2026-12-26 for replacement or owner-approved removal. Mac and ThinkPad samples already reach D1. Verify [retention](runbooks/MACHINE_TELEMETRY.md#retention-and-history) when records age out. VPS installation remains blocked.
2. **M2 and M5** · [Dashboard production](runbooks/PRIVATE_DASHBOARD.md#current-deployment) passed M5 at 01:31:04 ICT on 2026-12-20. Version `7d789e10` serves all traffic. Ardia verified Activity and its audit log on navigation, Refresh and direct load. Overview v6, Machines, machine history and FinOps also passed. Observe a natural cold load and a newly issued session when available. Leave Access, active sessions and caches alone.
3. **Billing** · GitHub returned `denied`. Preserve `ops/billing-read-once` unchanged. No retry pending [owner remediation](ROADMAP.md#m2-acceptance-checklist). Keep old observations private and obtain owner approval before deletion.
4. **M6** · Repeat the [provisional report](reports/m6/2026-12-19-placement.md) after at least one day and 288 samples per node. Review [remaining work](PROJECT_STATE.md#chưa-làm) before any placement decision.
