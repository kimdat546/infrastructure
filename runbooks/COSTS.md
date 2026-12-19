# Costs, quotas and connections

Goal: USD 0 incremental cash spend, not a guarantee of zero provider bill. Current subscriptions, energy, domains and taxes are separate. Agent never pays, upgrades or exceeds a free tier; when a service nears its free limit, stop work that could incur cost there and notify the owner (AGENTS.md, *Chính sách tự động*). (Merged from the former `CONNECT.md` on 2026-12-19.)

## Cost record per provider
Record plan, period start/end, currency, included quota, consumed, balance, expiration (if credit), accrued amount, actual billed, cash paid, data source and timestamp. Unknown stays null. Credits do not equal transferable cash. Distinguish daily and monthly quota; do not sum different units.

- GitHub: Actions usage, artifacts, packages, Codespaces; check account budget and stop-usage setting before active workflows.
- Cloudflare: Workers requests/CPU, D1 reads/writes/storage, R2 storage/operations, Pages/Workers builds and billing separately. Inventory counts are not consumption.
- Vercel: Hobby limitations and dashboard usage; billing endpoint returned 404 — verify in the dashboard, never read as zero.
- Docker: runtime per size, account-specific eligible credit, expiry; unknown or stale balance blocks any new potentially billable job.
- External API: Gemini, Convex, Contentful, Maps, payment and email providers as needed.
- Servers: fixed VPS cost, domains, ThinkPad measured power and electricity rate, backup storage.

Alert at 70/90/100 percent of provider-specific quota; block new paid work if data is unavailable or the budget is exceeded. Provider limits and job TTLs must be enforced independently of documentation.

## Billing collectors
See [packages/finops](../packages/finops/README.md). GitHub usage uses calendar month UTC and Cloudflare uses complete UTC days; do not add results or count usage and the summary twice. GitHub discounts include public/self-hosted runner discounts, so remaining included credit is not inferred.

- **GitHub**: inspect https://github.com/settings/billing for included compute, usage, storage and budgets. The last owner-triggered read ([run 50371587506](https://github.com/kimdat546/infrastructure/actions/runs/50371587506), 2026-12-19) returned `denied`; a new read needs the owner to fix the credential first. Monthly billing stays Unknown.
- **Cloudflare**: OAuth Billing Read reads subscriptions; usage/history/credits need the dedicated read-only billing token. No Billing Write. https://dash.cloudflare.com/

## Connecting a system
One connection at a time; no secrets in chat or repo. Record test date, operation, scope and result, never token values. New secrets or account connections are always-ask items.

1. **Docker Sandbox**: verify eligible account, expiration and credit in the billing UI. Read-only list only; no compute job without an explicit owner decision with maximum size/time/cost and verified pause/delete. Do not rotate accounts to evade terms.
2. **VPS**: hostname, uptime, nproc, `free -h`, `df -h /`, `docker ps`, `docker stats --no-stream`; never dump environments, secrets, IPs or process arguments. Change nothing.
3. **Mac/Coolify**: confirm version and reachability inside the private network; read-only API permission if supported, not root. No public dashboard or API.
4. **Headscale/Tailscale**: inspect existing ACL and version; confirm only the intended host/port is reachable. ACL changes that expose a service are always-ask.
5. **Monitoring**: sanitized telemetry only ([machine telemetry](MACHINE_TELEMETRY.md)); no credentials or private user data in metrics.

Acceptance for every connection: read succeeds, intended identity verified, denied operations stay denied, no production mutation. If a connector lacks permission, use a manual export; never bypass access controls.
