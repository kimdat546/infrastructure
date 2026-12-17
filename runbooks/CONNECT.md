# Connection runbook

Do one connection at a time; no secrets in chat or repo. Record test date, operation, scope and result, never token values.

1. **Cloudflare billing**: OAuth Billing Read confirmed and subscription read succeeds; usage/history/credits still 403. Dedicated CLOUDFLARE_BILLING_TOKEN authenticated four endpoints in first probe; usage normalization remains pending. See packages/finops/cloudflare/README.md for offline and separately approved live tests. No Billing Write. Dashboard: https://dash.cloudflare.com/
2. **GitHub billing**: inspect https://github.com/settings/billing ; verify actual included compute, current usage, storage and budgets. Owner screenshot confirms GH_BILLING_TOKEN exists; Plan Read-only is owner-reported. GitHub reserves GITHUB_ for system names. See packages/finops/github/README.md. Verify actual budget amount and stop usage from dashboard; no live token test or new workflow yet.
3. **Docker Sandbox**: verify eligible account, expiration and credit in billing UI. Owner stores scoped PAT in protected secret store only when a workflow is approved. Test list without creation. First compute job needs explicit approval, maximum size/time/cost and verified pause/delete. Do not rotate accounts to evade terms.
4. **VPS**: collect hostname, uptime, nproc, free -h, df -h /, docker ps and docker stats --no-stream; do not dump environments, secrets, IPs or process arguments. Do not change anything.
5. **Mac/Coolify**: confirm Coolify version and reachability inside existing private network. Use read-only API permission if supported, not root. No public dashboard or API.
6. **Headscale/Tailscale**: inspect existing ACL and version; design narrow, temporary CI identity or outbound telemetry. Confirm that only intended host/port is reachable. Do not change ACL without approval.
7. **Monitoring**: start with sanitized local telemetry; store no credentials or private user data in metrics. New Worker/D1 or agent install requires approval.
8. **Vercel**: billing endpoint returned 404; verify dashboard, do not interpret as zero.

Every connection has acceptance gate: read succeeds, intended identity verified, denied operations remain denied, no production mutation. If direct connector lacks permission, use manual export or approved bridge; never bypass access controls.
