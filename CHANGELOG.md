# Changelog

## 2026-12-17 — Phase 1 bootstrap
- Establish private control-plane documentation and machine-readable snapshots/policies from existing conversation and prior API reads.
- Record missing billing and remote connectivity explicitly.
- Add inert workflow guidance and offline validator; no enabled CI, external deployments or cloud resource provisioning.

## 2026-12-17 — Phase 2 Cloudflare collector (prepared)
- Record verified MCP subscription snapshot, OAuth scope, denied endpoints and owner-reported separate token.
- Add GET-only collector, safe normalization, CLI and offline mock tests; 14 assertions passed.
- Prepare manual workflow as inert template only; no jobs executed, no live token use, no provider changes.

## 2026-12-17 — Phase 2 GitHub and unified FinOps (prepared)
- Add GitHub personal usage/preview summary adapter, offline tests, standalone CLI and combined provider report.
- 16 GitHub and 6 integration mock assertions passed in JS authoring runtime; retain Cloudflare tests. No live tokens, provider mutations, workflow execution or paid resources.
- Add GitHub billing inventory; actual quota and spending budget unknown. Prepare combined disabled workflow template.

## 2026-12-17 — GitHub dashboard baseline
- Record owner-provided billing overview and budgets screenshots, including account-specific compute, storage, discounted subscription and repository count.
- Record five displayed $0 hard-stop budgets and enabled included alerts. Preserve unknown invoice and untested live token status. No active workflow or provider settings changed.

## 2026-12-17 — First authorized live FinOps probe
- Re-run mock tests; native Node 22.23.5 three test suites and Python inventory validator passed in GitHub-hosted runner.
- One live attempt: GitHub secret unavailable; Cloudflare four HTTP 200 responses, usage normalization failed. Record sanitized evidence and blockers, leave actual invoice and usage unknown.
- Remove temporary one-shot workflow; no repeat runs, no schedules, no production changes or paid resource provisioning.

## 2026-12-17 — Correct GitHub secret name and prepare usage diagnostics
- Use GH_BILLING_TOKEN (owner screenshot) in CLI, inactive template and current inventory. Prior probe retained as historical evidence.
- Add bounded, allowlisted shape diagnostics for Cloudflare usage responses; preserve fail-closed semantics. No live test or workflow activation.

## 2026-12-17 — Second authorized live FinOps probe
- Native tests and inventory validator pass on corrected secret/diagnostic revision.
- Both secrets injected; GitHub billing endpoints denied (403), Cloudflare usage wrapper mismatch identified via type-only diagnostic. Preserve unknown usage and invoice.
- Save sanitized report, remove temporary workflow, no rerun/schedule, budget change or deployment.

Phase 3 foundation (2026-12-17): Docker v0 auth/list-only adapter and pure cost/lifecycle guards; no create/exec/stop/delete, no token or live call. Proposed 30-minute work/60-minute provider TTL, $0.50 estimated cap, policy disabled. Credit $185.35 historical; eligibility, expiry and features unknown. Cloudflare wrapper patch offline; inner row schema/count semantics unverified. GitHub 403 documentation conflict and sanitized diagnostics; root cause unknown. See packages/compute/docker/README.md and runbooks/GITHUB_BILLING_403.md. Next: eligible account verification, scoped token, separately approved list-only probe. No workflow or resource creation.

2026-12-17 Docker connection preparation: owner reports DOCKER_SANDBOX_USERNAME and DOCKER_SANDBOX_PAT saved with Cloud Sandboxes access. Not independently verified. Inert manual template at templates/workflows/docker-list-read.yml.disabled; no active workflow, no Docker requests. Auth/list status and bounded pagination/shape diagnostics added; still no account identity, active count, credit or full inventory inference. Execution disabled. Next gate: refresh GitHub quota/budget, separate owner approval for one metadata-only probe; confirm Docker promo expiry before any compute. No resources or costs initiated.

## Docker read-only preflight — 2026-12-17
Owner approved one 3-minute workflow conditional on verified current quota. GitHub billing connector cannot read personal quota; previous API probes returned 403. Prior $17.81 remaining and $0 hard-stop budget are historical, not refreshed. Live workflow blocked before activation. Native Node 22.16.0 offline test passed (1 test case, 29 mock assertions); three local file hashes matched commit 979b940; global fetch denied. No GitHub runner, Docker request, credential use, sandbox change or deployment. See reports/compute/2026-12-17-docker-read-preflight.json. Need fresh GitHub dashboard quota and budget evidence before any live run.

## Docker metadata-only live probe — 2026-12-17
Fresh owner screenshots at 19:25 local show $0.20/$18 compute used, $17.80 remaining, $0.34 metered and discounts, $0 billable Actions, 0/2 GB storage, five $0 budgets Usage blocked, included alerts On. Infrastructure gross $0.01 before run. Owner's conditional approval satisfied for one read-only job. Run 50052500739 attempt 1 succeeded, ~9 seconds wall-clock, 3-minute timeout. Native Node 22.23.5 test passed (29 mock assertions), Python validator passed. Both Docker secrets present; auth POST and list GET HTTP 200; 3 returned, 3 reported total. No identity, complete inventory, active count, credit or expiry verified. No sandbox mutation or remote exec. Temporary workflow removed (20e096b); no rerun or schedule. Actual billed minutes and cash after probe unknown. See reports/compute/2026-12-17-docker-read-live.json. Next: verify account credit, promo expiry, active sandbox status and provider TTL/capabilities before any separate compute authorization. Execution stays disabled.

## Docker Agentic Platform Console baseline — 2026-12-17 19:30 ICT
Owner clarified service Console is https://agentic-platform.docker.com/ (usage: /usage; sandbox list: /sandboxes), not Docker Hub, Desktop or local runtime. Docker docs confirm separate pay-as-you-go subscription, shared cloud Console/CLI/API access on the subscribed personal account; retain previously verified v0 auth/list endpoints. Owner screenshots show settled $221.07, accrued $35.72 before tax, applied -$35.72, available $185.35 unchanged. UI displays billed Jan 1 and cycle Dec 1 - Feb 1; preserve display without reconciling dates. Show credits collapsed: expiry and eligibility not verified. Three visible Shell sandboxes all Paused, timeout action Stop: mono-reset-log ($0.56/h running rate), mono-settings-parity ($0.56/h), web-box ($0.14/h). Zero visible running; count matches prior API count, but API identity and per-resource match not verified. No action on existing sandboxes; no new resources, API calls or workflows. Execution remains disabled. Next: expand Show credits, verify credit expiry/eligibility and account-specific TTL/tariff before any separately approved compute. Phase 3B code-only work may proceed upon owner request.

## Phase 3B offline lifecycle simulation — 2026-12-17
Owner expanded Agentic Platform credits: $225 WeAreDevelopers 2026 Promotion and $25 Signup Credit both Active, expires May 1 2027 (date only). Available $185.35, settled $221.07, accrued $35.72. Exact displayed USD/sec: micro .00001944, small .00003889, medium .00007778, large .00015556, XL .00031111. Snapshot, not a live billing or eligibility verification. Phase 3B adds pure lifecycle intent builders, state transitions, credit/TTL/ownership gates and report-only orphan detection. First proposed task Micro fixed echo, 300s work, 3600s provider TTL Delete, $0.069984 estimated compute reserve ($0.07 cap), $1 minimum available. No wire payload or live transport; cannot execute even if policy changed. All pre-existing resources protected, including mono-reset-log, mono-settings-parity, web-box. Five native Node v22.16.0 test cases passed with global fetch blocked. API v0 operation paths documented, actual mutation schemas and account capabilities still unverified. Durable journal/lease, independent ownership evidence, crash recovery, restricted network and provider hard overage protection remain acceptance gates; not implemented by pure simulation. No workflow, Docker call, sandbox mutation, deployment, or credit used. Next: review exact v0 OpenAPI and hard-stop capabilities, then offline integration and separately approved preflight. Do not enable execution.

## Phase 3C — local journal and locked adapter (2026-12-17)
Added adapter.mjs, journal.mjs and adapter.test.mjs. Native Node 22.16.0: 7/7 tests pass; exact blob hashes checked before publishing. Journal writes current state through fsync + atomic rename, checksum, private local directory, exclusive file creation lock; preserves intent before create/exec/delete and returned ID even on invalid TTL. Recovery is manual report-only, no automatic lock stealing, no retry, no adoption by name. Scope is one trusted persistent local filesystem; not distributed, not an audit history, not a substitute for a durable shared state service on ephemeral runners. Mock receipt/account/inventory flags are not authenticated proof. Request builder allows fixed v0 routes only, no wire body/headers and sendLive always throws. Documented create fields display_name, timeout_seconds, on_timeout; host feature support required. v0 exec can resume stopped sandbox if enabled and rejects Idempotency-Key; do not retry exec. Exact full OpenAPI and account features could not be fetched, no full schema validation or live mutation transport. Billing pay-as-you-go, usage may lag 48h; no provider hard-stop verified; $0.07 estimated reserve is not a hard billing cap. Keep execution disabled, no live API calls or GitHub Actions, no sandbox changes, no deployment, no credit consumed. See runbooks/DOCKER_ADAPTER_PREPARATION.md and reports/compute/2026-12-17-phase3c-offline.json.
