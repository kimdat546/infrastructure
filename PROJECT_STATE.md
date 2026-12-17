# Project state

As of 2026-12-17. Phase 2 Cloudflare billing collector preparation. No deployments, workflow activation, external resource creation or new credentials authorized.

| Area | State | Evidence / next action |
|---|---|---|
| GitHub | Connected | New private repo metadata confirms read/push permission; verify commit after publishing |
| Cloudflare | Partial | Inventory and subscriptions read succeed; OAuth Billing Read confirmed; usage/history/credits 403; owner-reported separate token not tested |
| Vercel | Partial | Project inventory read succeeds; billing 404 |
| ThinkPad | Snapshot | Owner docker ps/stats and repo inventory; no live connection |
| VPS | Owner-reported | Need sanitized system/container snapshot |
| Mac/Coolify | Owner-reported | Need version and read API inside tailnet |
| Headscale | Not connected | Design restricted CI access; do not expose services |
| Docker Sandbox | Screenshot only | Need approved account, expiry, billing method and authenticated read-only list |
| GitHub billing | Unknown | Obtain supported read credential or manual dashboard snapshot |
| Monitoring / dashboard | Not implemented | Wait for baseline and budget safeguards |

## Next step
Review the Phase 2 collector and offline tests. Verify GitHub Actions usage/budget before any workflow. Obtain explicit approval for a live read test using the scoped token (or run locally); no active workflow exists. Record real baseline and quota reset periods. Collect VPS snapshot in parallel if owner wishes. No compute job until cost gates are satisfied. See runbooks/CONNECT.md.

## Cloudflare collector
Implemented read-only REST adapter and CLI; 14 offline mock assertions passed in JavaScript runtime. Node test file prepared; live token not accessed. No resources or active workflows created. Billing baseline remains incomplete.
