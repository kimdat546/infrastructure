# Infrastructure handoff

**2026-12-19 ICT** · [Operating policy](AGENTS.md) · [Current evidence](PROJECT_STATE.md) · [Acceptance gates](ROADMAP.md) · [History](CHANGELOG.md)

Reviewed through `main` at `9c3ee35` (PR #23). M1 accepted offline. Dashboard option A and telemetry v2 are deployed. The [M3 probe](runbooks/M3_JOBS.md) is restricted to main. The repository remains public. Keep private data out of Git and preserve the USD 0 incremental spend target.

## Next checks

1. **M4** · Confirm [ThinkPad](runbooks/THINKPAD_PILOT.md#live-status-on-2026-12-19-installed-observed) updated from bootstrap to signed `agent-1` via journal `installed` and state `active:1`. Review the offer before 2026-12-26 for replacement or owner-approved removal. Mac and ThinkPad samples already reach D1. Verify [retention](runbooks/MACHINE_TELEMETRY.md#retention-and-history) when records age out. VPS installation remains blocked.
2. **M2 and M5** · Dashboard first load (2026-12-19, `fix/dashboard-first-load`) reproduced offline and fixed in source only. [Current evidence](PROJECT_STATE.md#dashboard-and-billing) separates the owner report and Cloudflare aggregates from the reproduction. After a separately authorized release, verify a naturally cold signed-in Overview and warm refresh, snapshot age, actual days available, Machines and Activity. Confirm HTTP 200 on `/api/v1/machines` and `/api/v1/machine-history`. Production use of [infra release](runbooks/RELEASE.md) is owner-reported.
3. **Billing** · GitHub returned `denied`. Preserve `ops/billing-read-once` unchanged. No retry pending [owner remediation](ROADMAP.md#m2-acceptance-checklist). Keep old observations private and obtain owner approval before deletion.
4. **M6** · Repeat the [provisional report](reports/m6/2026-12-19-placement.md) after at least one day and 288 samples per node. Review [remaining work](PROJECT_STATE.md#chưa-làm) before any placement decision.
