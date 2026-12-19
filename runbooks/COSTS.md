# Cost and quota runbook

Goal: USD 0 incremental cash spend, not a guarantee of zero provider bill. Current subscriptions, energy, domains and taxes are separate.

Record for each provider: plan, period start/end, currency, included quota, consumed, balance, expiration (if credit), accrued amount, actual billed, cash paid, data source and timestamp. Unknown stays null. Credits do not equal transferable cash. Distinguish daily and monthly quota; do not sum different units.

- GitHub: Actions usage, artifacts, packages, Codespaces; check account budget and stop-usage setting before active workflows.
- Cloudflare: Workers requests/CPU, D1 reads/writes/storage, R2 storage/operations, Pages/Workers builds and billing separately. Inventory counts are not consumption.
- Vercel: Hobby limitations and dashboard usage; last billing query 404.
- Docker: runtime per size, account-specific eligible credit, expiry, estimated compute, model inference separately; unknown or stale balance blocks new potentially billable job.
- External API: Gemini, Convex, Contentful, Maps, payment and email providers as needed.
- Servers: fixed VPS cost, domains, ThinkPad measured power and electricity rate, backup storage.

Start with manual weekly snapshot; automate only after owner approval. Alert at 70/90/100 percent of provider-specific quota, block new paid work if data unavailable or budget exceeded. Provider limits and job TTLs must be enforced independently of documentation.

## Unified collector
See packages/finops/README.md. GitHub usage uses calendar month UTC and Cloudflare uses complete UTC days; do not add results or count usage and preview summary twice. GitHub discounts include public/self-hosted runner discounts, so remaining included credit is not inferred. Dashboard evidence is required for personal spending budgets. Both dedicated tokens are owner-reported, not verified.
