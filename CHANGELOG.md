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
