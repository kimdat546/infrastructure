# Project state

As of 2026-12-17. Phase 3 Compute Bridge foundation; Phase 2 billing partial. No deployments, workflow activation, external resource creation or new credentials authorized.

| Area | State | Evidence / next action |
|---|---|---|
| GitHub | Connected | New private repo metadata confirms read/push permission; verify commit after publishing |
| Cloudflare | Partial | Inventory and subscriptions read succeed; OAuth Billing Read confirmed; usage/history/credits 403; separate token authenticated all four endpoints on first live probe; usage result wrapper mismatch identified; nested row format unknown |
| Vercel | Partial | Project inventory read succeeds; billing 404 |
| ThinkPad | Snapshot | Owner docker ps/stats and repo inventory; no live connection |
| VPS | Owner-reported | Need sanitized system/container snapshot |
| Mac/Coolify | Owner-reported | Need version and read API inside tailnet |
| Headscale | Not connected | Design restricted CI access; do not expose services |
| Docker Agentic Platform | Metadata API verified + Console snapshot | 3 API rows; 3 visible paused in Console; $185.35 available at 19:30 ICT; identity/expiry unverified; execution disabled |
| GitHub billing | Dashboard snapshot verified | Owner screenshots: $0.20/$18 compute used, $17.80 remaining (latest pre-probe screenshot), $0 Actions billable, five $0 budgets show Usage blocked, included alerts On; first live probe received no GitHub billing secret; GH_BILLING_TOKEN received in second probe; usage and summary both 403 |
| Monitoring / dashboard | Not implemented | Wait for baseline and budget safeguards |

## Next step
Review the Phase 2 collector and offline tests. GitHub Actions usage/budget dashboard snapshot obtained 2026-12-17; recheck freshness before any workflow. Obtain explicit approval for a live read test using the scoped token (or run locally); no active workflow exists. Record real baseline and quota reset periods. Collect VPS snapshot in parallel if owner wishes. No compute job until cost gates are satisfied. See runbooks/CONNECT.md.

## Cloudflare collector
Implemented read-only REST adapter and CLI; 14 offline mock assertions passed in JavaScript runtime. Node test file prepared; live token not accessed. No resources or active workflows created. Billing baseline remains incomplete.

## GitHub and unified FinOps collector
Implemented GitHub personal usage and preview summary adapter, standalone CLI and shared FinOps runner. 16 GitHub mock assertions and 6 integration mock assertions passed in the authoring JavaScript runtime; Node wrappers prepared, not yet executed. Both tokens remain untested. Unified report preserves windows and unknown costs; no workflow or spend guard activated. GitHub Billing Overview and budget/stop usage now observed through screenshots; no workflow authorized. See packages/finops/README.md.

## GitHub dashboard baseline — 2026-12-17
Owner-provided screenshots confirm discounted Pro subscription $0/month (2 years remaining displayed), $0.33 metered and $0.33 included discounts, $0 Actions billable, $0.19/$18 compute and 0/2 GB Actions storage. Five account budgets (Actions, Codespaces, Packages, Git LFS, All AI Credit SKUs) show $0 and Usage blocked; included alerts On. Account header shows 117 repositories; earlier 100-item scan retained separately. See inventory/github-billing.json. Next: native offline tests and separately approved one-time live billing probe; no workflow activated, no budget changes, no paid resources. Dashboard snapshot is not a live token test or invoice.

## First live FinOps probe — 2026-12-17
One owner-approved run, GitHub Actions run 50012850737, attempt 1, 3-minute timeout, completed in about 12 seconds wall-clock. Native Node 22.23.5 tests: 3 suites / 36 assertions passed; Python inventory validator passed. Cloudflare dedicated token returned HTTP 200 on all four endpoints: 5 subscriptions ($0 returned base price), 4 history rows, credit balance 0 cents (currency unknown); usage normalization failed, usage remains unknown. GitHub secret was unavailable to runner, no GitHub billing request made. Partial result / exit 2. No rerun, no schedules. Temporary workflow removed from isolated branch. No main or production changes. See reports/finops/2026-12-17-first-live-probe.json. Next: verify exact repository Actions secret name/scope, inspect Cloudflare usage contract and prepare shape-only diagnostic; any further workflow requires fresh owner approval. Actual billed compute and invoice unknown; no new potentially billable jobs authorized.

## Secret naming correction and Cloudflare diagnostics
GH_BILLING_TOKEN confirmed in repository secrets by owner screenshot; GITHUB_ prefix is reserved. Templates and CLIs use GH_BILLING_TOKEN. Cloudflare usage parser retains documented contract; bounded type-only diagnostics added for malformed HTTP 200 responses. No raw values, dynamic keys or error text emitted. Exact live response shape still unknown. Further one-time run requires fresh owner approval; no active workflow or paid resources.

## Second live FinOps probe — 2026-12-17
Owner approved one run only. Run 50015800381 attempt 1, timeout 3 minutes; 20 seconds approximate wall-clock. Native Node 22.23.5: 3 suites / 39 assertions passed; Python inventory validator passed. Both secrets present; GitHub usage and summary HTTP 403, cause not determined. Cloudflare four endpoints HTTP 200; usage result wrapper is object with data array and numeric rows, nested row schema unknown. No usage or invoice inferred. Partial / exit 2. Temporary workflow removed, no rerun or schedule. See reports/finops/2026-12-17-second-live-probe.json. Next: investigate GitHub token permission/account eligibility and support Cloudflare wrapper with strict tests; another live run requires fresh approval and budget check. Actual billed minutes and cash cost unknown. No budget, production or main changes.

Phase 3 foundation (2026-12-17): Docker v0 auth/list-only adapter and pure cost/lifecycle guards; no create/exec/stop/delete, no token or live call. Proposed 30-minute work/60-minute provider TTL, $0.50 estimated cap, policy disabled. Credit $185.35 historical; eligibility, expiry and features unknown. Cloudflare wrapper patch offline; inner row schema/count semantics unverified. GitHub 403 documentation conflict and sanitized diagnostics; root cause unknown. See packages/compute/docker/README.md and runbooks/GITHUB_BILLING_403.md. Next: eligible account verification, scoped token, separately approved list-only probe. No workflow or resource creation.
Offline JS mock assertions passed: {"cloudflare":22,"github":18,"docker":24}. Native Node wrappers not executed for this revision.

2026-12-17 Docker connection preparation: owner reports DOCKER_SANDBOX_USERNAME and DOCKER_SANDBOX_PAT saved with Cloud Sandboxes access. Not independently verified. Inert manual template at templates/workflows/docker-list-read.yml.disabled; no active workflow, no Docker requests. Auth/list status and bounded pagination/shape diagnostics added; still no account identity, active count, credit or full inventory inference. Execution disabled. Next gate: refresh GitHub quota/budget, separate owner approval for one metadata-only probe; confirm Docker promo expiry before any compute. No resources or costs initiated.
Docker mock assertions passed in offline JS harness: 29. Native Node wrapper not run in this revision.

## Docker read-only preflight — 2026-12-17
Owner approved one 3-minute workflow conditional on verified current quota. GitHub billing connector cannot read personal quota; previous API probes returned 403. Prior $17.81 remaining and $0 hard-stop budget are historical, not refreshed. Live workflow blocked before activation. Native Node 22.16.0 offline test passed (1 test case, 29 mock assertions); three local file hashes matched commit 979b940; global fetch denied. No GitHub runner, Docker request, credential use, sandbox change or deployment. See reports/compute/2026-12-17-docker-read-preflight.json. Need fresh GitHub dashboard quota and budget evidence before any live run.

## Docker metadata-only live probe — 2026-12-17
Fresh owner screenshots at 19:25 local show $0.20/$18 compute used, $17.80 remaining, $0.34 metered and discounts, $0 billable Actions, 0/2 GB storage, five $0 budgets Usage blocked, included alerts On. Infrastructure gross $0.01 before run. Owner's conditional approval satisfied for one read-only job. Run 50052500739 attempt 1 succeeded, ~9 seconds wall-clock, 3-minute timeout. Native Node 22.23.5 test passed (29 mock assertions), Python validator passed. Both Docker secrets present; auth POST and list GET HTTP 200; 3 returned, 3 reported total. No identity, complete inventory, active count, credit or expiry verified. No sandbox mutation or remote exec. Temporary workflow removed (20e096b); no rerun or schedule. Actual billed minutes and cash after probe unknown. See reports/compute/2026-12-17-docker-read-live.json. Next: verify account credit, promo expiry, active sandbox status and provider TTL/capabilities before any separate compute authorization. Execution stays disabled.

## Docker Agentic Platform Console baseline — 2026-12-17 19:30 ICT
Owner clarified service Console is https://agentic-platform.docker.com/ (usage: /usage; sandbox list: /sandboxes), not Docker Hub, Desktop or local runtime. Docker docs confirm separate pay-as-you-go subscription, shared cloud Console/CLI/API access on the subscribed personal account; retain previously verified v0 auth/list endpoints. Owner screenshots show settled $221.07, accrued $35.72 before tax, applied -$35.72, available $185.35 unchanged. UI displays billed Jan 1 and cycle Dec 1 - Feb 1; preserve display without reconciling dates. Show credits collapsed: expiry and eligibility not verified. Three visible Shell sandboxes all Paused, timeout action Stop: mono-reset-log ($0.56/h running rate), mono-settings-parity ($0.56/h), web-box ($0.14/h). Zero visible running; count matches prior API count, but API identity and per-resource match not verified. No action on existing sandboxes; no new resources, API calls or workflows. Execution remains disabled. Next: expand Show credits, verify credit expiry/eligibility and account-specific TTL/tariff before any separately approved compute. Phase 3B code-only work may proceed upon owner request.
