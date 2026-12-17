# Project state

As of 2026-12-17. Phase 1 foundation. No deployments, workflow activation, external resource creation or new credentials authorized.

| Area | State | Evidence / next action |
|---|---|---|
| GitHub | Connected | New private repo metadata confirms read/push permission; verify commit after publishing |
| Cloudflare | Partial | Inventory read succeeds; Billing Read 403 |
| Vercel | Partial | Project inventory read succeeds; billing 404 |
| ThinkPad | Snapshot | Owner docker ps/stats and repo inventory; no live connection |
| VPS | Owner-reported | Need sanitized system/container snapshot |
| Mac/Coolify | Owner-reported | Need version and read API inside tailnet |
| Headscale | Not connected | Design restricted CI access; do not expose services |
| Docker Sandbox | Screenshot only | Need approved account, expiry, billing method and authenticated read-only list |
| GitHub billing | Unknown | Obtain supported read credential or manual dashboard snapshot |
| Monitoring / dashboard | Not implemented | Wait for baseline and budget safeguards |

## Next step
Review/accept foundation, then resolve Cloudflare Billing Read and GitHub Actions usage first. Record real baseline and quota reset periods. Collect VPS snapshot in parallel if owner wishes. No compute job until cost gates are satisfied. See runbooks/CONNECT.md.
