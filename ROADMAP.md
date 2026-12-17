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

## Phase 3B offline lifecycle simulation — 2026-12-17
Owner expanded Agentic Platform credits: $225 WeAreDevelopers 2026 Promotion and $25 Signup Credit both Active, expires May 1 2027 (date only). Available $185.35, settled $221.07, accrued $35.72. Exact displayed USD/sec: micro .00001944, small .00003889, medium .00007778, large .00015556, XL .00031111. Snapshot, not a live billing or eligibility verification. Phase 3B adds pure lifecycle intent builders, state transitions, credit/TTL/ownership gates and report-only orphan detection. First proposed task Micro fixed echo, 300s work, 3600s provider TTL Delete, $0.069984 estimated compute reserve ($0.07 cap), $1 minimum available. No wire payload or live transport; cannot execute even if policy changed. All pre-existing resources protected, including mono-reset-log, mono-settings-parity, web-box. Five native Node v22.16.0 test cases passed with global fetch blocked. API v0 operation paths documented, actual mutation schemas and account capabilities still unverified. Durable journal/lease, independent ownership evidence, crash recovery, restricted network and provider hard overage protection remain acceptance gates; not implemented by pure simulation. No workflow, Docker call, sandbox mutation, deployment, or credit used. Next: review exact v0 OpenAPI and hard-stop capabilities, then offline integration and separately approved preflight. Do not enable execution.

## Phase 3C — local journal and locked adapter (2026-12-17)
Added adapter.mjs, journal.mjs and adapter.test.mjs. Native Node 22.16.0: 7/7 tests pass; exact blob hashes checked before publishing. Journal writes current state through fsync + atomic rename, checksum, private local directory, exclusive file creation lock; preserves intent before create/exec/delete and returned ID even on invalid TTL. Recovery is manual report-only, no automatic lock stealing, no retry, no adoption by name. Scope is one trusted persistent local filesystem; not distributed, not an audit history, not a substitute for a durable shared state service on ephemeral runners. Mock receipt/account/inventory flags are not authenticated proof. Request builder allows fixed v0 routes only, no wire body/headers and sendLive always throws. Documented create fields display_name, timeout_seconds, on_timeout; host feature support required. v0 exec can resume stopped sandbox if enabled and rejects Idempotency-Key; do not retry exec. Exact full OpenAPI and account features could not be fetched, no full schema validation or live mutation transport. Billing pay-as-you-go, usage may lag 48h; no provider hard-stop verified; $0.07 estimated reserve is not a hard billing cap. Keep execution disabled, no live API calls or GitHub Actions, no sandbox changes, no deployment, no credit consumed. See runbooks/DOCKER_ADAPTER_PREPARATION.md and reports/compute/2026-12-17-phase3c-offline.json.

## Phase 3D — discovery and shared-state design (2026-12-17)
Prepared Docker v0 discovery collector: fixed Hub PAT exchange + three GETs (openapi, features, sandboxes). Explicit approval flag; bounded streaming JSON, 10s/request, no retry/redirect; reports raw OpenAPI SHA-256 and operation presence, not full schema; features served/inputs are host evidence, not permission or TTL guarantees. Protected name comparison is corroboration only, no account identity endpoint confirmed in public v0 docs; identity stays false, no credential/ID/raw response logged. No API called. SQLite Durable Object proposed as isolated future transactional coordinator on existing Cloudflare account; no reuse of production DBs or provisioned resources. Pure shared-model tests cover fencing, reservation, expiry and ambiguous create; no deployed or distributed implementation. Six native Node 22.16.0 tests passed, exact source hashes checked. All mutation/compute disabled, hard stop unverified. Next: separately approved read-only probe, full contract capture/review, authoritative account identity and billing safeguards; separate shared backend approval. See runbooks/DOCKER_DISCOVERY.md and runbooks/COMPUTE_SHARED_STATE.md. No workflow, Docker API call, deploy or credit consumption.

## Phase R0–R1 / dashboard direction — 2026-12-17
Owner accepted Rust-first + TypeScript presentation and PostHog-inspired independent Retro Tactile design. ADR docs/adr/0001-rust-first.md, DESIGN.md and runbooks/RUST_MIGRATION.md added. Minimal dependency-free Cargo workspace and pure money/observation/disabled decision scaffold staged; 3 Rust tests authored but not executed because local cargo/rustc absent; no generated Cargo.lock or exact toolchain pin yet. No JS modules removed or moved. Phase 3E paused pending migration parity, fresh quota and reviewed authorization for Rust probe. No Docker/Cloudflare provider API calls, workflows, resources, deployment or credit consumption. R1 validation remains pending; no cutover or compute authorization.
