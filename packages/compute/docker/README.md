# Docker Compute Bridge — disabled foundation

2026-12-17. Node 22+, no third-party dependencies. Only POST https://hub.docker.com/v2/auth/token (credential exchange, not provisioning), GET https://public-api.docker.com/v0/sandboxes. /v0 experimental. No create, exec, resume, stop, delete, remote shell, scheduler or file transfer. List schema not verified live; returns count for recognized first response only, not complete inventory. No automatic retry or redirect.

Sources: https://docs.docker.com/ai/sandboxes-api/authentication/ ; https://docs.docker.com/reference/api/sandboxes/latest/ ; https://docs.docker.com/ai/sandboxes-api/limits/ ; https://docs.docker.com/agentic-platform/sandboxes ; https://docs.docker.com/security/access-tokens/reference/ ; https://docs.docker.com/agentic-platform/signup/ .

Offline: `node --test packages/compute/docker/foundation.test.mjs`. Estimate full provider TTL, not just work time. Proposed 30 min work, 60 min TTL (Console documents 1–24h; API capability unverified), delete on expiry, one job, $0.50 estimated credit cap; no production. Rates rounded from owner's screenshot, not verified current tariff. Billing can lag 48h; no guarantee of zero cash spend. Unknown/stale credit, eligibility, identity, concurrency, pricing or safeguards block creation. A local timeout, stop request or 202 does not confirm deletion. Persist owned resource identity before work; reconcile ambiguous creates without retry; confirm absence independently; no account rotation or cleanup of unrelated resources. Lifecycle guards are pure planning, not a remote lifecycle executor.

## Connection
1. Confirm one eligible individual Docker account, credit expiration, available balance and active sandboxes in Usage & billing. Do not pool accounts.
2. Docker Home > Account settings > Personal access tokens: short-lived dedicated PAT, Allow Cloud Sandboxes access (sandbox:use); minimize other scopes. This is NOT a read-only permission; it can create and manage billable sandboxes. Proposed repository Secrets DOCKER_SANDBOX_USERNAME and DOCKER_SANDBOX_PAT. Never paste token in chat/source/logs. Do not install a workflow now.
3. After separate approval, use trusted local Node with credentials injected by a secret manager, or a separately reviewed one-time list-only workflow. `node packages/compute/docker/cli.mjs --approved-list`. Verify account identity, schema/pagination and no new sandbox before subsequent work.
4. Future creation requires fresh credit evidence, verified capabilities, serialized concurrency, provider TTL, separate approval and explicit remote cleanup. Do not read process/file endpoints merely to inventory: some calls may resume compute. No model API keys yet.

No live Docker calls or resources created.
