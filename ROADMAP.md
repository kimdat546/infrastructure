# Roadmap and acceptance gates

## Phase 1 — Foundation
- Private repository, versioned inventory, technical memory, policies, connection/cost runbooks, inert scaffolding.
- Validate data consistency and verify published files. No enabled workflows.

## Phase 2 — Read-only billing and inventory
- Cloudflare Billing Read or dedicated read-only collector; GitHub usage reports; Vercel billing verification; Docker credit/expiry manual or supported API.
- Gate: distinguish actual billed, accrued, promo credit, estimates and unknown; record freshness, currency and reset periods; no new billable jobs while unknown.

## Phase 3 — Compute bridge
- Owner creates scoped Docker credential outside chat; approved job spec, cost cap, TTL, cleanup, orphan detection. First list only, then explicit approval for bounded test. Verify terminal state and estimated/actual cost.
- Prefer included GitHub-hosted runner. No self-hosted runner on ThinkPad until peak resource measurements, isolation and owner approval.

## Phase 4 — Private network
- Verify Headscale version/ACL and Coolify version/availability. Read-only telemetry outbound or restricted ephemeral CI node. No blanket tailnet access, no public SSH/Coolify/Docker.
- Gate: network allowlist test and denied access outside scope; owner approval before any server install.

## Phase 5 — Observability
- Lightweight dashboard, alerts, retention, secret handling. Start from static reports; consider Cloudflare Worker + separate D1 only after explicit provisioning approval and usage baseline. Verify missing data shown as unknown, not zero.

## Phase 6 — Deployment
- Isolated demo branch and staging resource only, approved spend, build/test, immutable artifact, health check, rollback. Production approval separately.
- Compare Cloudflare migrations with existing Vercel behavior, including image/SSR/runtime and external API dependencies. Do not delete old deployments until verified rollback.

## Phase 7 — Optimization
- Workload placement using measured capacity, actual quota and costs. Periodic review, backups and restore drill. No new schedule until approved.

Phase 3 foundation (2026-12-17): Docker v0 auth/list-only adapter and pure cost/lifecycle guards; no create/exec/stop/delete, no token or live call. Proposed 30-minute work/60-minute provider TTL, $0.50 estimated cap, policy disabled. Credit $185.35 historical; eligibility, expiry and features unknown. Cloudflare wrapper patch offline; inner row schema/count semantics unverified. GitHub 403 documentation conflict and sanitized diagnostics; root cause unknown. See packages/compute/docker/README.md and runbooks/GITHUB_BILLING_403.md. Next: eligible account verification, scoped token, separately approved list-only probe. No workflow or resource creation.
