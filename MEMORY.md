# Technical memory — 2026-12-17

Owner: kimdat546. Communication: Vietnamese. Objective: zero incremental cash spending by using existing resources; reliable coding, testing, deployment and cost visibility. This is repository-based context, not automatic ChatGPT memory.

- GitHub Pro (owner-reported); 100 accessible repositories in pre-bootstrap scan (64 public, 36 private). Vercel Hobby (owner-reported), 7 projects. Cloudflare API connected for inventory and subscription reads; usage/history/credits still returned 403 after OAuth Billing Read was confirmed.
- Mac runs Coolify locally via OrbStack, controlling remote VPS and ThinkPad; exact current Coolify version and availability unknown. Mac may be offline, so do not rely on it for always-on monitoring.
- VPS: Debian, Docker, 4 GB RAM, private tailnet services; live CPU/disk/container inventory unknown.
- ThinkPad E480: Debian 13, i5-8250U, 7.7 GiB memory, 225 GiB root filesystem. Owner snapshot: 16 running containers, Dify stack and AdGuard Home; 3.6 GiB available RAM. Keep heavy builds off this host initially. Existing Headscale/Tailscale, encrypted age config backups and etckeeper documented in thinkpad-server.
- Cloudflare: 4 zones, 8 Workers, 7 D1, 5 R2, 1 Pages, 7 Access applications, no tunnels returned by list API. Inventory does not prove usage or billing. Avoid exposing private services.
- Docker Agentic Platform: owner reports promo USD 250 on accounts; one screenshot shows USD 185.35 available, USD 35.72 current accrued compute and USD 221.07 settled credit. Do not pool or rotate accounts to bypass terms; verify eligibility/expiration before use. API not connected.
- Existing Minevo uses SvelteKit/Vercel, Hono, Bun, Cloudflare D1, Gemini and Telegram. Other projects use Next.js, Contentful, Convex and/or PostgreSQL. No migration yet.
- Vercel billing query returned 404 costs_not_found; not proof of zero charges. GitHub billing dashboard snapshot verified; live token pending. Cloudflare Billing Read confirmed; specific usage/history/credits endpoints still denied. Owner reports a separate read-only token stored in GitHub Secrets as CLOUDFLARE_BILLING_TOKEN, not tested.

Source links: https://github.com/kimdat546/thinkpad-server/blob/main/README.md ; https://github.com/kimdat546/thinkpad-server/blob/main/inventory/system.md ; https://github.com/kimdat546/minevo/blob/main/README.md . Runtime snapshots and Docker billing from owner in conversation, not live telemetry.

Phase 2: see inventory/cloudflare-billing.json and packages/finops/cloudflare/README.md. Returned subscription prices sum to USD 0, not actual accrued cost. R2 PAYGO is active.

Phase 2 GitHub: owner now confirms GH_BILLING_TOKEN saved in GitHub Secrets with Plan Read-only (reported scope). No live API usage or invoice verified; dashboard quota/budget snapshot subsequently obtained. GitHub collector and unified report available in draft PR #1. GitHub calendar month and Cloudflare usage windows are separate; no summed cost or inferred remaining credit.

GitHub dashboard screenshots 2026-12-17: Pro $0/month ($4 discount, 2 years remaining displayed); 117 repositories in UI vs 100 accessible in earlier scan. December compute $0.19/$18, $17.81 remaining; storage 0/2 GB (account display); Actions billable $0. Five account-level $0 hard-stop budgets displayed (Actions, Codespaces, Packages, Git LFS, All AI Credit SKUs), included alerts On. No live token test; actual invoice and cash paid remain unknown.

Live FinOps probe 2026-12-17: run 50012850737. Native Node 3 suites / 36 checks and Python inventory validator pass. GitHub token env was empty; no GitHub request. Cloudflare token authenticated all four endpoints HTTP 200; usage response failed normalization, history 4 rows, credit 0 cents currency unknown, 5 subscriptions sum $0 base price. One attempt, partial result; temporary workflow removed. No second run approved. See reports/finops/2026-12-17-first-live-probe.json.

Current secret name: GH_BILLING_TOKEN, confirmed by owner screenshot. GITHUB_ is a reserved Actions custom secret prefix. Prior first live probe did not receive a GitHub token. No further live run approved yet.

Second live probe 2026-12-17: run 50015800381. Node 3 suites / 39 assertions, Python validator pass. Both secrets present. GitHub usage and summary 403, exact cause unknown. Cloudflare usage HTTP 200 wrapper object containing data array and numeric rows, inner rows not sampled; usage remains unknown. All other Cloudflare billing endpoints normalized. Workflow removed. No further live run authorized. See reports/finops/2026-12-17-second-live-probe.json.

Phase 3 foundation (2026-12-17): Docker v0 auth/list-only adapter and pure cost/lifecycle guards; no create/exec/stop/delete, no token or live call. Proposed 30-minute work/60-minute provider TTL, $0.50 estimated cap, policy disabled. Credit $185.35 historical; eligibility, expiry and features unknown. Cloudflare wrapper patch offline; inner row schema/count semantics unverified. GitHub 403 documentation conflict and sanitized diagnostics; root cause unknown. See packages/compute/docker/README.md and runbooks/GITHUB_BILLING_403.md. Next: eligible account verification, scoped token, separately approved list-only probe. No workflow or resource creation.

2026-12-17 Docker connection preparation: owner reports DOCKER_SANDBOX_USERNAME and DOCKER_SANDBOX_PAT saved with Cloud Sandboxes access. Not independently verified. Inert manual template at templates/workflows/docker-list-read.yml.disabled; no active workflow, no Docker requests. Auth/list status and bounded pagination/shape diagnostics added; still no account identity, active count, credit or full inventory inference. Execution disabled. Next gate: refresh GitHub quota/budget, separate owner approval for one metadata-only probe; confirm Docker promo expiry before any compute. No resources or costs initiated.

## Docker read-only preflight — 2026-12-17
Owner approved one 3-minute workflow conditional on verified current quota. GitHub billing connector cannot read personal quota; previous API probes returned 403. Prior $17.81 remaining and $0 hard-stop budget are historical, not refreshed. Live workflow blocked before activation. Native Node 22.16.0 offline test passed (1 test case, 29 mock assertions); three local file hashes matched commit 979b940; global fetch denied. No GitHub runner, Docker request, credential use, sandbox change or deployment. See reports/compute/2026-12-17-docker-read-preflight.json. Need fresh GitHub dashboard quota and budget evidence before any live run.
