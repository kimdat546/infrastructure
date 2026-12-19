# Infrastructure handoff

**2026-12-20 ICT** · [Operating policy](AGENTS.md) · [Current evidence](PROJECT_STATE.md) · [Acceptance gates](ROADMAP.md) · [History](CHANGELOG.md)

> **M4 · VPS enrollment complete (2026-12-19).** The owner confirmed Mac, ThinkPad and one VPS on Machines (3/3). The [VPS timer](runbooks/VPS_TRACKING.md) runs every five minutes without an updater. Earlier references to a VPS installation block are historical. Keep only one sender on this host.

Reviewed through `main` at `9c3ee35` (PR #23). M1 accepted offline. Dashboard option A and telemetry v2 are deployed. The [M3 probe](runbooks/M3_JOBS.md) is restricted to main. The repository remains public. Keep private data out of Git and preserve the USD 0 incremental spend target.

## ThinkPad (M4)

**Build 1 failed its probe and is quarantined at `high=1`.** SSH and D1 checks on 2026-12-19 confirmed that build 0 still sends samples with the diagnostic updater from `d1f0221`. The systemd state mount has `noexec`. See the [diagnosis and rollback procedure](runbooks/THINKPAD_PILOT.md#quarantine-and-diagnostic-updater--2026-12-19).

Hold promotion until the updater fix is merged, installed and verified. Recheck the next build number before release. Review the offer before 2026-12-26 for replacement or owner-approved removal. Mac and ThinkPad samples reach D1. Verify [retention](runbooks/MACHINE_TELEMETRY.md#retention-and-history) when records age out. VPS installation remains blocked.

## Checklist

**Item 1 is closed.** It records the original acceptance test that build 1 failed. Do not retry build 1 or edit state. Follow the [current M4 steps](#thinkpad-m4) above. **Items 2–4 remain open.**

1. **M4** · Confirm [ThinkPad](runbooks/THINKPAD_PILOT.md#live-status-on-2026-12-19-installed-observed) updated from bootstrap to signed `agent-1` via journal `installed` and state `active:1`. Review the offer before 2026-12-26 for replacement or owner-approved removal. Mac and ThinkPad samples already reach D1. Verify [retention](runbooks/MACHINE_TELEMETRY.md#retention-and-history) when records age out. VPS installation remains blocked.
2. **M2 and M5** · Production held at plan on 2026-12-20. The [Dashboard session review](runbooks/PRIVATE_DASHBOARD.md#dashboard-read-session) proposes 730 hours for read-only access. Confirm the numeric application preset and owner access before release. The current Worker still enforces seven days. After owner integration and green CI, repeat the [production checks](runbooks/RELEASE.md#dashboard-production-hold) on the new SHA. Do not apply the old plan. Verify signed-in Overview v6 on a natural cold load and warm refresh, actual history coverage, Machines, machine history and Activity.
3. **Billing** · GitHub returned `denied`. Preserve `ops/billing-read-once` unchanged. No retry pending [owner remediation](ROADMAP.md#m2-acceptance-checklist). Keep old observations private and obtain owner approval before deletion.
4. **M6** · Repeat the [provisional report](reports/m6/2026-12-19-placement.md) after at least one day and 288 samples per node. Review [remaining work](PROJECT_STATE.md#chưa-làm) before any placement decision.
