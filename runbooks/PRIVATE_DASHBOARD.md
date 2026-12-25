# Private dashboard on Cloudflare Workers

## Overview

**INFRA-49 interface.** The single Vietnamese Overview shows machine cards and compact service status. Machine details live at `/machines/mac/`, `/machines/thinkpad-e480/` and `/machines/vps/`. The former page URLs (with or without trailing slash) redirect to `/`; missing slashes on these three detail routes redirect to the corresponding fixed canonical page, after Access authorization. No redirect for API routes. The machines API is unchanged. Service data comes from the separately implemented `/api/v1/services` contract; absent or invalid service evidence remains unknown. Existing live-data caching and billing leases remain in place. Page refresh is visibility-aware (5 minutes), with one delayed reread for an older-than-one-hour provider snapshot. Historical deployment paragraphs below describe the releases at their respective dates.

[infra.hypercoding.dev](https://infra.hypercoding.dev) serves the private SvelteKit build and same-origin Rust WebAssembly API from one Worker. The previous [loopback origin](PRIVATE_STATIC_ACCEPTANCE.md) remains an independent local option. No VPS or Tunnel is needed to serve the dashboard. Mac and ThinkPad report through the separate telemetry receiver. The dashboard has no cron trigger. From the [live data release](#live-provider-data-option-a) on, the Worker reads Cloudflare and GitHub itself with read-only tokens and caches the result for one hour; the operator refresh path and the D1 `observations` table are retired.

## Current deployment

**Dashboard v17, 2026-12-25 ICT.** Production `4b16ce4f-8e3d-4c33-8031-c7afb7a39dd3` came from `69f1075d` ([PR #70](https://github.com/kimdat546/infrastructure/pull/70)). [Main CI 51754357665](https://github.com/kimdat546/infrastructure/actions/runs/51754357665) passed 4/4; apply and verify passed around 16:30–16:31 ICT. Rollback: [production v16](#previous-069a0d73-deployment), `069a0d73-6e62-49cb-8332-6546421b5e6a`.

- **Access before release:** One-time PIN and GitHub only; Accept all and instant auth off. The same Allow policy as on the previous read had one rule; its contents were **not** reopened this time. Session: one month; HTTP Only on, OPTIONS bypass off, no public path.
- **Owner session, about 19:20–19:33 ICT:** Overview and all three machine detail pages loaded. Vaultwarden backup showed a real timestamp, confirming `CF_READ_TOKEN` could list R2 objects. The header read “Cập nhật vừa xong”; GitHub read “Phải trả $0”. The first Cloudflare snapshot came from the older cache; the next read returned fresh data, as expected with stale-while-revalidate.

## Previous 069a0d73 deployment

**Dashboard v16, 2026-12-25 ICT (MonoInfra release record).** Production version
`069a0d73-6e62-49cb-8332-6546421b5e6a` came from `438373b9` ([#67](https://github.com/kimdat546/infrastructure/pull/67), [#68](https://github.com/kimdat546/infrastructure/pull/68)).
Apply and verify succeeded at approximately 14:33–14:34 ICT; [main CI 51746741175](https://github.com/kimdat546/infrastructure/actions/runs/51746741175) passed all four jobs. Rollback target: [v15](#previous-504f9b14-deployment), `504f9b14-f15c-4dce-80bc-f8578c7da8db`.

Before release, Access was read back: One-time PIN and GitHub only; Accept all off; one Allow policy for the single owner email; application session one month, inherited by the policy; HTTP Only enabled; OPTIONS bypass off.
The owner session showed all three machines online. Four issues remained in this release: unknown backup status, a future-time warning on the browser's own last-read timestamp, missing net billing labeled unknown during the scheduled reread, and a duplicated heading for a single warning group. These were the v16 observations; see the [v17 owner check](#current-deployment) for the subsequent rollout.

## Previous 504f9b14 deployment

**Dashboard v15, 2026-12-23 ICT (MonoInfra release record).** Production version
`504f9b14-f15c-4dce-80bc-f8578c7da8db` served 100% from `acd788d8` ([#63](https://github.com/kimdat546/infrastructure/pull/63) and [#64](https://github.com/kimdat546/infrastructure/pull/64)).
Apply: 16:23:05; verify: 16:23:50 ICT. The production rollback target was
[v14](#previous-078f3acb-deployment), `078f3acb-c2b3-4906-b1b2-bb3509634322`.
Staging was `24599855-08fd-4f14-800f-89bb4cfd184d`, not the rollback target.

MonoInfra re-read Access at about 16:04 ICT against the [checklist](#access-configuration-checklist).
Signed in after rollout, MonoInfra saw data on Overview, Machines, Resources,
FinOps and Activity; Compute, Projects and Network redirected to Resources,
and Policies to Overview. GitHub Billing displayed usage figures. These were
functional checks: no screenshot review or owner test was reported. They
do not resolve the Cloudflare subscription-count or Workers reconciliation questions below.

## Previous 078f3acb deployment

**2026-12-23 ICT · owner-reported production snapshot.** Version 14
(`078f3acb-c2b3-4906-b1b2-bb3509634322`) served 100% of dashboard traffic.
It was built from `43f6aff61a830fe2f585c4e33fb5bd4405841462`
([PR #61](https://github.com/kimdat546/infrastructure/pull/61)).
[Main CI 51277992056](https://github.com/kimdat546/infrastructure/actions/runs/51277992056)
passed before deployment. Staging version: `36f7de94-7f5c-419a-8f09-0d3498a3325e`.
The rollback target for this production release is [version 13](#previous-7d789e10-deployment),
`7d789e10-2d8d-4aed-aa4e-21d7fad35b5c`, not the staging version or a Git SHA.

- **Release and Access:** production plan, apply (14:57) and verify (14:58) all exited 0. The workers.dev and preview URLs were disabled. An unauthenticated request got a 302 redirect to Access. The Access configuration was re-read on December 23 and was unchanged; the check made no changes.
- **Signed-in dashboard:** GitHub December usage showed USD 7.89 gross and USD 0 net (usage, not an invoice). D1 showed 1,240,495 rows read for December 16–22, matching the owner's direct Cloudflare GraphQL result for the same dates. Machines showed fresh data for 3/3.
- **Still open:** the dashboard showed five Cloudflare subscriptions and the Billing page six; the reason is unknown. Workers request counts were not independently reconciled. The D1 match does not verify them.

## Previous 7d789e10 deployment

**2026-12-20 ICT · version 13, `7d789e10`, at 100%.** M5 released [`4fcf1bd88d26`](https://github.com/kimdat546/infrastructure/commit/4fcf1bd88d26fcbec8e7fcd999ab6ed283f475c5) from the Mac with Wrangler OAuth after [main CI](https://github.com/kimdat546/infrastructure/actions/runs/50523379894) passed. [PR #32](https://github.com/kimdat546/infrastructure/pull/32) uses the authenticated Dashboard snapshot for the Activity reading on schemas 4–6.

| Module | Bytes | SHA-256 |
|---|---|---|
| api.wasm | 131705 | `fd23f9654b848ff1195d80f2476cec30c58f7ddccd4f4ebad1f16cf76631eba4` |
| assets.js | 275495 | `b2d367bbb4b3e1d047fa8b10452c850018ba235dfee763a44afb641890a2aac0` |
| worker.js | 45012 | `014188ba32fcaf431ad21e23f44d6f809602861494edfcb533a7f87e99d5484e` |

- **Release.** Plan completed at 01:28:48, apply at 01:30:10 and independent verify at 01:31:04 ICT. All three passed ten HTTP probes on the first attempt and in two confirmation rounds. The live module digests matched the pinned build. Only `assets.js` changed.
- **Scope.** All seven bindings were inherited. D1, the six secret binding names and types, runtime, domain and routes matched version 12. Public DNS resolved, workers.dev and previews stayed off and 20 anonymous paths redirected to the expected Access login before and after release. The [Access checklist](#access-configuration-checklist) showed no drift.
- **Activity.** With an existing Ardia session and the service worker active, internal navigation, Refresh evidence and a direct page load all showed Latest provider reading and Agent audit log. The reading time matched the snapshot and the displayed request and error counts were valid. The page showed no `Additional records unavailable` message. Each load used one Dashboard request and one audit request, both HTTP 200. No secondary `/api/v1/activity` request was made.
- **Other checks.** Overview v6 and Refresh each returned 200 with a dated snapshot. Machines showed three fresh samples. Both machine APIs returned 200. FinOps loaded with the invoice marked unknown. A new 730-hour session and a natural cold load remain unverified.
- **Rollback.** The verified target in this release's private apply evidence is [version 12](#previous-68b9b121-deployment). It supports the same 730-hour ceiling but still makes the separate Activity request. No rollback occurred.

## Previous 68b9b121 deployment

**2026-12-20 ICT · version 12, `68b9b121`, at 100%.** M5 released [`aed36c89e571`](https://github.com/kimdat546/infrastructure/commit/aed36c89e571f5aba4590f2f2c385993e385cc65) from the Mac with Wrangler OAuth after [main CI](https://github.com/kimdat546/infrastructure/actions/runs/50519851718) passed. This includes the 30-second total wait and bounded retry for Overview (#28) and the [730-hour Dashboard read ceiling](#dashboard-read-session) (#30).

| Module | Bytes | SHA-256 |
|---|---|---|
| api.wasm | 131705 | `fd23f9654b848ff1195d80f2476cec30c58f7ddccd4f4ebad1f16cf76631eba4` |
| assets.js | 275271 | `ad88aa29ef59379eddc21c4d3aca2ab6508e12df76f85ce7a7c5443dd90744f8` |
| worker.js | 45012 | `014188ba32fcaf431ad21e23f44d6f809602861494edfcb533a7f87e99d5484e` |

- **Release evidence.** The fresh plan completed at 00:55:30, apply at 00:57:07 and independent verify at 00:57:58 ICT. Each passed ten HTTP probes in three rounds. Version-specific module digests matched the pinned build during apply and verify.
- **Scope.** M5 inherited all seven bindings. The D1 binding, six secret binding names and types, runtime date and flags matched version 11. The sole production domain, public DNS resolution, absence of matching routes and disabled workers.dev and previews were checked before and after. All 20 anonymous paths redirected to the expected Access login. Access and DNS were unchanged.
- **Existing session.** Ardia loaded the new UI. Overview v6 and Refresh each completed with one HTTP 200 response and a dated snapshot. The chart showed 30 of 30 days. Machines showed three fresh samples, both machine endpoints returned 200 and FinOps showed an unknown invoice. Cache state was not established. A newly issued 730-hour session remains untested.
- **Finding at release, addressed in version 13.** Activity audit loaded, but Ardia reported `ERR_FAILED` for the latest provider reading without an HTTP status. Direct navigation to `/api/v1/activity` displayed the service worker's offline page. Its 200 status cannot establish API success. The Activity handler and service worker sources match version 11. See the [Activity investigation](../PROJECT_STATE.md#dashboard-and-billing).
- **Historical rollback target.** Version 12 had verified version 11 (`6266af44`) as its fallback. Follow the [seven-day compatibility constraints](#rollback-to-the-seven-day-worker). No rollback occurred.

## Previous 6266af44 deployment

The following record describes the 2026-12-19 rollout. Its rollback instructions and Access settings are historical.

Deployed 2026-12-19 09:32 UTC (16:32 ICT) by the agent under the owner's "deploy đi" (15:46 ICT), which covered this Worker's live-data release (PR #17) together with the telemetry v2 migration and receiver (PR #18). Source is `main` at [9c1f762](https://github.com/kimdat546/infrastructure/commit/9c1f762). Worker version **`6266af44-b409-4b28-98f6-cec5f1a27896`** (number 11, tag `9c1f762`) is active at 100%. It went live 15 s after migration `0002` was applied to `infra-machines` (see [telemetry v2 migration](MACHINE_TELEMETRY.md#telemetry-v2-migration)). The modules downloaded from the API after the deploy are byte-identical to the local build. Status: observed via API. Caveat: `content/v2` ignores `?version=` and returns the **active** deployment (`b0ba659`). Each comparison was made while the compared version was active, so the result holds. It was re-checked at ~11:05 UTC with `6266af44` still active and the same digests.

| Module | Bytes | SHA-256 |
|---|---|---|
| api.wasm | 131705 | `fd23f9654b848ff1195d80f2476cec30c58f7ddccd4f4ebad1f16cf76631eba4` |
| assets.js | 273180 | `067ce0b92d07300891fb81a48e0b365149b7a5dddbd6c9b373186c89abb4f107` |
| worker.js | 45012 | `592d5849cc3f43573794dab083b827f7f5673a8209dc127fb0610e2252a021fa` |

- **Rollback target:** version `f675f850-06e3-4e24-b21b-717cdd38506c` (number 10, `2ba7cbe`, digests under [Previous 2ba7cbe deployment](#previous-2ba7cbe-deployment)). Its own bindings include `HISTORY`, and the database is untouched, so its provider data works again at once. It reads `latest_samples`, which the migration renamed, so after a Worker-only rollback `/api/v1/machines` fails closed (503) until `0002-rollback.sql` is also applied (see the telemetry runbook). Command: `wrangler versions deploy f675f850-06e3-4e24-b21b-717cdd38506c@100% --name infra-dashboard`. Session Duration is already 7 days and `f675f850` accepts that, so Access needs no change first.
- **How it was uploaded:** `POST /workers/scripts/infra-dashboard/versions` with `main_module` `worker.js`, `compatibility_date` `2026-07-30` and no flags. The 7 bindings `AUDIENCE`, `CF_READ_TOKEN`, `GH_READ_TOKEN`, `ISSUER`, `MACHINES`, `OWNER` and `STORAGE` were sent as `{"type":"inherit"}`, so no secret value was read or re-entered. **`HISTORY` was left out, so it is unbound from this version. The database `infra-dashboard-history` and its `observations` rows were not touched.** The version was uploaded before the migration and promoted with `wrangler versions deploy <id>@100%` right after it.
- **Unchanged (checked after the deploy):** custom domain `infra.hypercoding.dev` (production, previews off) is the only domain. workers.dev and previews are disabled. compat date, `usage_model` `standard`, no routes, no Access, DNS or other Worker change.
- **Tests before the upload (macOS, Node 24.24.0, locked `npm ci`):** the dashboard CI job (`prepare-demo`, `check`, `build`, `npm test`) passed 10/10 Playwright tests. `scripts/validate_edge.sh` exited 0, covering signed HTTP (8 pages, 24 assets, 2 endpoints), Workerd with Chromium (all eight routes), the live refresh and Cache API checks, telemetry v2 migrate-qa, and node tests 18/18 and 24/24. The Linux VPS `/proc` gate was **NOT RUN** on macOS, as documented.
- **Live checks without login (after the deploy):** 14 paths returned **302** to `kimdat546.cloudflareaccess.com/cdn-cgi/access/login/infra.hypercoding.dev`: `/`, `/finops/`, `/machines/`, `/api/v1/{machines,machine-history,session,activity,storage,audit}`, `/manifest.webmanifest`, `/service-worker.js`, `/icons/icon-192.png`, `/offline.html` and `/__infra-cache/live-v1/record`. A bogus `CF_Authorization` cookie, a bogus `Cf-Access-Jwt-Assertion` header and a POST also got 302.
- **Signed-in refresh unverified.** Analytics through 09:47 UTC showed no Worker request after deployment. Through 13:39 UTC (analytics, plus `wrangler tail` 09:53–13:05 UTC), the only request to reach the Worker was `GET /_app/version.json` → 200 at 10:27:18 UTC (the PWA update check), so the new Worker accepts a real owner Access session. No `/api/*` request arrived, so the live refresh has not run: there is no live-data result and no `live_data_refresh_failed` code yet. The local Cloudflare probe used separate OAuth credentials. Check both Worker tokens through the owner session. GitHub Billing remains unknown after [denial](../PROJECT_STATE.md#dashboard-and-billing).
- **[chờ chủ, deferred] Verify** with [step 4 below](#deploy-and-clean-up-owner-steps). If the API shows *API unavailable*, read the fixed code: `cloudflare:<step>:401/403` means `CF_READ_TOKEN` lacks the read permission for that step (for example `cloudflare:workers:403` needs Workers Scripts Read). `github:user:401` or `github:repos:403` means `GH_READ_TOKEN` needs Metadata read on all repositories and Plan read. The agent does not change tokens.

The dashboard adds four read-only endpoints behind the same origin, Access and assertion checks. All reject query parameters and non-GET methods. No extra module was added. Rolldown bundles the shared validators into the Worker entry point while the separate receiver runs on its own exact hostname.

| Endpoint | Source and limits |
|---|---|
| /api/v1/activity | The latest live reading only: collection time plus the account's Workers request/error estimate since UTC midnight (from the cached live record). Cumulative daily readings must never be summed across the same UTC day. |
| /api/v1/storage | Seven most recent complete UTC days, from Cloudflare's D1/R2 Analytics API; the legacy STORAGE binding is not read by this candidate. |
| /api/v1/audit | Latest 20 validated device reports from MACHINES, newest receipt first. |
| /api/v1/machines | MACHINES is bound. Validates at most three latest readings. The browser can preview local files independently. See [machine telemetry](MACHINE_TELEMETRY.md). |
| /api/v1/machine-history | Hourly telemetry aggregates for the last seven days. Verify HTTP 200 for both machine endpoints after sign-in. |

**Storage analytics.** The [version 14 check](#previous-078f3acb-deployment) compared the D1 result for one specific window; it did not verify R2. FinOps reads the [fixed read-only query](../apps/edge/storage.graphql) using the existing CF_READ_TOKEN and single verified account. R2 spans UTC midnight seven days ago (inclusive) to midnight today (exclusive); D1 uses the corresponding inclusive dates through yesterday. Each dataset must supply exactly one valid group per date. Join by date, not array order. A missing group is **Unknown**, not zero. Reject unexpected dates, duplicates, invalid totals, wrong account, denial and malformed responses. Only the projection or a fixed Unknown reason is cached in the existing Cache API, at most an hour and never across a new UTC day. A storage failure does not invalidate Overview. No cron, binding migration or fallback to the old snapshot.

**What Activity covers.** The [ThinkPad unit](../deploy/thinkpad/infra-pilot.service) runs `infra-updater tick`. Its [pilot](../crates/infra-native/src/bin/infra-updater/pilot.rs) sends signed lifecycle and sample-outcome events to `/v1/audit`. The [Mac LaunchAgent](../deploy/mac/dev.hypercoding.infra-agent.plist) and [VPS service](../deploy/vps/infra-vps.service) run `infra-agent push`, which sends measurements only to `/v1/samples`. The [receiver](../apps/telemetry/receiver.ts) writes audit events to `agent_audit` separately from machine samples. A ThinkPad-only audit log is therefore expected with these installers; it is not evidence that the other two machines stopped reporting. No agent reinstall or receiver change is necessary.

**What the subscription count means.** It counts unique subscription IDs returned by Cloudflare's [account-scoped List Subscriptions API](https://developers.cloudflare.com/api/accounts/subscriptions/methods/get/). It neither counts zones nor reconstructs rows in the Billing UI. The API documents `page` and `per_page` (maximum 50); we request up to four pages, validate pagination and deduplicate by rejecting repeated IDs. An incomplete or inconsistent list is Unknown, not a first-page total. The previous collector already rejected responses advertising more than one page. The endpoint contract does not promise the Billing UI's exact list or identify which product accounts for any difference. Never add a Workers Free row by inference.

The owner reports Workers Free. The [documented Workers reference](https://developers.cloudflare.com/workers/platform/limits/) is 100,000 requests per day, resetting at midnight UTC. The v6 Rust API compares only the account's intra-day request estimate to that reference. Dashboard requests are already included. Subrequests are a separate metric. The highest reached threshold from the cost policy is surfaced at 70%, 90% or 100%. Previous UTC days are labeled past even before the 24-hour stale boundary. The UI presents the collection cutoff. No projection, verified remaining balance, external notifications or spending authorization follows from this comparison.

Overview, Compute and FinOps show 30 or 7 complete UTC days. The selected metric controls the total, daily bars and previous-week comparison. A zero comparison baseline displays its raw value. Current-day traffic stays in a separate partial window. Neither series authorizes spending. Charts use aggregate estimates across the account. No invoice is inferred from request counts.

## Live provider data (option A)

Status (2026-12-19): merged (PR #17) and **deployed** 09:32 UTC as version `6266af44` without the `HISTORY` binding (see [version 11](#previous-6266af44-deployment)). No table was dropped. `infra-dashboard-history` untouched. Owner decision 2026-12-19 ("option A"): the dashboard Worker fetches its own data with read-only tokens instead of the owner-run operator writing snapshots to D1 (manual refreshes and screenshots were too painful).

### How it works
- Code: [`apps/edge/live.ts`](../apps/edge/live.ts) (collection, limits, cache), [`apps/edge/worker-data.ts`](../apps/edge/worker-data.ts) (Rust/Wasm validation and rendering), tests in [`apps/edge/live.test.ts`](../apps/edge/live.test.ts) and the Miniflare suite [`apps/edge/test.ts`](../apps/edge/test.ts).
- Secrets on Worker `infra-dashboard` (owner reports both are already set): `CF_READ_TOKEN` (Cloudflare API token, read-only: Account Analytics, Workers Scripts, D1, R2, Access Apps and Policies, Cloudflare Tunnel, Billing, Zone, Zone Analytics; one account) and `GH_READ_TOKEN` (GitHub fine-grained token: Metadata read on all repositories + Plan read). Tokens are read only from `env`, sent only in the `Authorization` header to `api.cloudflare.com` / `api.github.com`, and never logged, cached or returned. Failure logs carry a fixed code only, for example `live_data_refresh_failed cloudflare:workers:401`.
- Each refresh reads (at most 30 provider subrequests; Workers Free allows 50 per invocation including the Access certs fetch and Cache API calls):
  - Cloudflare `GET /accounts` (exactly one account, else fail), then the eight lists of the old collector: Workers scripts (must include `infra-dashboard`), Pages projects, D1 databases, R2 buckets, zones of that account, Access apps, non-deleted Tunnels, subscriptions. Subscription records are paginated as described above; the other seven lists still require one complete page.
  - Billing probes `billing/usage` and `billing/credits`: readable / denied (403) / unknown. No amounts.
  - GraphQL `workersInvocationsAdaptive`: today from UTC midnight to the last complete minute (account and `infra-dashboard`), the dataset's `settings` (`notOlderThan`, `maxDuration`), then the daily series clamped to what those limits allow.
  - GitHub `GET /user` (login must be `kimdat546`) and `GET /user/repos?affiliation=owner` (≤10 pages of 100). Only repositories whose `owner.login` is `kimdat546` are counted; collaborator and organization repositories are ignored. The `infrastructure` repository must be present.
- Each call times out after 8 s; a refresh has a 25 s budget; bodies are capped at 4 MiB. Core inventory or Workers-traffic errors still fail the Overview refresh. A subscription-count gap is Unknown; supplementary FinOps reads have isolated failure states.
- The candidate record is rendered through the same Rust/Wasm API (v6) before it may be cached. The inventory layout and fail-closed checks are unchanged (see the position table below).

### What is unknown, and why
- **Deployments (positions 11–14)** came from Vercel through the operator's connector. The Worker has no Vercel token, so they are `-1` and the API returns `vercel: {projects: null, …}`; the UI shows *Unknown · No deployment source connected*. **Vercel costs (position 18)** is likewise `-1` → `unknown`.
- **30-day series and the Free plan.** Cloudflare documents Workers metrics for "a time range within the last 32 days" and at least 30–31 days for adaptive datasets on every plan, but no exact `workersInvocationsAdaptive` retention for Workers Free was found ([Workers metrics](https://developers.cloudflare.com/workers/observability/metrics-and-analytics/), [GraphQL limits](https://developers.cloudflare.com/analytics/graphql-api/limits/), [settings node](https://developers.cloudflare.com/analytics/graphql-api/features/discovery/settings/)). So the Worker does not assume: it reads `notOlderThan`/`maxDuration` for the account on every refresh and requests only complete UTC days inside them. A day outside the window is stored as `[date,-1,-1,-1]`, returned as `[date,null,null,null]` (only before available days), and the chart shows *Analytics retain N of 30 days* with hatched *n/a* bars. A retained day with no analytics group had no invocations and is 0. Status: dataset settings read 2026-12-19 by the agent (90 d / 32 d) imply 30 of 30; the Worker's own N is **not yet observed** (no signed-in load since the deploy); record it in PROJECT_STATE.md.

### Cache (Cache API, `caches.default`)
- Key `https://infra.hypercoding.dev/__infra-cache/live-v1/record` (not a route; the Worker returns 404 for that path and Cache API entries are never served to visitors directly). `DATA_VERSION` in `live.ts` changes the key when the layout changes.
- Fresh for 1 hour (`FRESH_SECONDS`). An older record is served immediately and refreshed in `ctx.waitUntil` (stale-while-revalidate). With nothing cached the request refreshes inline; if that fails the API returns the existing fail-closed 503.
- A failed refresh never replaces the cached record; it keeps being served, and Rust marks it `stale` after 24 h as before. The record is kept up to 7 days (`KEEP_SECONDS`), after which it expires and the API fails closed until a refresh succeeds.
- A `refresh-lock` entry (5 minutes) spaces refresh attempts across isolates in one location, so an outage does not trigger a provider call per request. Cache API storage is per Cloudflare location, so each location refreshes on its own (expected: one or two locations for a single owner).
- Cost: Cache API, subrequests and Workers requests are included in Workers Free; one refresh per hour per location adds about 25 subrequests. No paid product is used.

### Snapshot contract (inventory positions)

| Positions | Contents |
|---|---|
| 0 | Collection time (Unix seconds) |
| 1–7 | Cloudflare scripts, Pages projects, D1 databases, R2 buckets, account zones, Access apps and non-deleted Tunnels |
| 8–10 | GitHub repositories owned by `kimdat546`: public, private, archived (archived overlaps the first two) |
| 11–14 | Deployment projects, ready, failed, missing: `-1` (no source in the Worker) |
| 15 | Cloudflare subscriptions |
| 16–18 | Cloudflare usage and credits API outcomes (1 readable, 0 denied, -1 unknown), Vercel costs `-1` |
| 19–24 | Account requests, errors, subrequests, then the same three for the dashboard Worker, UTC midnight to the last complete minute |

### Deploy and clean up (owner steps)
1. **[agent, done in source]** PR into `main` with tests; CI green.
2. **[done]** Merged as PR #17.
3. **[done 2026-12-19 09:32 UTC, agent, owner-approved] Deploy** Worker `infra-dashboard` from the merged commit using the steps in [Deployment, acceptance and recovery](#deployment-acceptance-and-recovery). Bindings after this release: `ISSUER`, `AUDIENCE`, `OWNER`, `STORAGE`, `MACHINES`, `CF_READ_TOKEN`, `GH_READ_TOKEN` (keep the existing secrets; do not re-enter values). **Remove the `HISTORY` D1 binding** from the Worker configuration in that deploy; the code no longer reads it. Keep the previous version ID for rollback.
4. **[chờ chủ] Verify** in a signed-in private window: Overview shows *Provider inventory · Snapshot* with a collection time within the last hour, real Cloudflare/GitHub counts, Vercel *Unknown*, and the Workers chart (note whether it says *Analytics retain N of 30 days*). Reload: the time must not change within the hour (served from cache). In Workers Logs look only for `live_data_refresh_failed <code>` lines; there must be none after the first load. If the API shows *API unavailable*, read the code: `cloudflare:<step>:401/403` = token permission, `github:user:...` = GitHub token, `cloudflare:analytics_settings` = analytics dataset not enabled.
5. **[chờ chủ] Export the old rows** (three observation rows, aggregate numbers only), from the repository root:
   `npx wrangler d1 execute infra-dashboard-history --remote --json --command "SELECT observed, inventory, days FROM observations ORDER BY observed" > .local/dashboard-observations-export-2026-12.json`
   Use a gitignored `.local/` directory inside the project. Verify three numeric rows and keep the export private.
6. **[chờ chủ, xóa dữ liệu — chủ xác nhận]** Only after steps 3–5 succeed: drop the table (`DROP TABLE observations;` on `infra-dashboard-history`) or delete the whole database `infra-dashboard-history`. The agent never runs this. No other service uses that database; do not touch `infra-machines`.

Rollback: redeploy the previous version with its `HISTORY` binding. Until step 6 the table and its rows are unchanged, so the old Worker works again immediately. After step 6 the old version would return 503 (fail closed).

### Retired operator path
`apps/edge/sync/*` (connector bridge, operator, append), `apps/edge/check-inventory.ts`, `apps/edge/append.sql`, `apps/edge/history.sql`, `apps/edge/history.graphql`, `apps/edge/traffic.graphql` and the Rust `prepare-observation` binary were deleted in this change; they are preserved in Git history (last at `2ba7cbe`). The operator also checked the Access application settings before writing; that check is now the manual list in [Access configuration checklist](#access-configuration-checklist). The seven-day operator trial (pinned at `8fb20c6`) must not be run again: it would fail closed on the missing `HISTORY` binding.

### Access configuration checklist
Before any Dashboard release and after any authorized Access change, compare the live settings with this checklist. **Stop on any other drift, missing evidence or wrong target.** M5's anonymous redirect tests cannot establish these settings.

- [ ] One self-hosted app, one destination for the exact hostname `infra.hypercoding.dev`, including all pages, assets and APIs. One Allow policy with a single owner-only email condition. Confirm owner access without recording an address or inspecting `OWNER`.
- [ ] Exactly One-time PIN and GitHub explicitly selected. Accept all providers off. No empty or duplicate provider list. HttpOnly on, OPTIONS bypass and WARP authentication off. Keep the global session unchanged.
- [x] [Duration verified](#dashboard-read-session) on 2026-12-20 at 00:38 ICT. **1 month** corresponds to `session_duration` = `730h` (2,628,000 seconds).
- [ ] Recheck for drift before release. The application must still use `730h` and the policy must inherit it without an override.
- [ ] Confirm account, DNS, custom domain, Worker version, runtime, all binding names and types including D1, and routes. The production domain must point only at `infra-dashboard`. Keep previews and workers.dev disabled, with no secondary routes. Preserve every binding by inheritance.
- [ ] Check the merged SHA and its CI, then make a fresh [M5 plan](RELEASE.md) for `dashboard`. Confirm the previous version and review the [seven-day rollback constraint](#rollback-to-the-seven-day-worker) before a separately authorized apply.

## Previous 2ba7cbe deployment

Served from 2026-12-19 08:50 UTC until 09:32 UTC as version `f675f850-06e3-4e24-b21b-717cdd38506c` (number 10, tag `2ba7cbe`, 7-day JWT #12 + PWA #13) with 8 bindings including D1 `HISTORY`. Modules (byte-identical to the 2ba7cbe build when deployed):

| Module | Bytes | SHA-256 |
|---|---|---|
| api.wasm | 132018 | `2ac6068e63891d06c35cb8b9ed1a90e48dd201bb4c3e91b2da56824986c8cf92` |
| assets.js | 270186 | `742377035348b7e4e9c982ab7c79cdc449417f26f3fdc8d737fe230087275689` |
| worker.js | 28414 | `e783bab51d7b846ce87666271887e9670b25cc2237833ce53c8b645aae0adbc9` |

Its own rollback target was `2d835858-9374-48e7-ab57-2056dc06a099` (b796167). Full deploy notes: CHANGELOG entry "Deploy dashboard Worker from main 2ba7cbe".

## Previous b796167 deployment

[b796167](https://github.com/kimdat546/infrastructure/commit/b796167b1f632718b09186ca26b09b922737adfe) served from 2026-12-18 until 2026-12-19 08:50 UTC. Its last version was `2d835858-9374-48e7-ab57-2056dc06a099`. Modules downloaded just before the 2ba7cbe deploy matched these digests. The owner confirmed sign-in on the original release.

| Module | SHA-256 |
|---|---|
| api.wasm | `f12e1429825cecec67f19f75058d57da67643a2a6fd452781ec7785d2c84b142` |
| assets.js | `7aeec93ac0aa8661d69342a96dd48cd25019387129f84b5ffa8a199e1d258afe` |
| worker.js | `bb98a45dd1b071169650af9deb4ab3b180e1985c9408bd650777942b3177d4b0` |

## Previous v5 deployment

The owner confirmed sign-in on the original release. [bfc7f40](https://github.com/kimdat546/infrastructure/commit/bfc7f402e1bc0a2ed0dd1526396ec858ef9ebbfe) served the previous release. Downloaded Worker modules matched the following SHA-256 digests.

| Module | SHA-256 |
|---|---|
| api.wasm | `fc6c06dd1f6c288981e3ba10254b7592c40873e7a41af059e26b9f7f78f62818` |
| assets.js | `da7801de8e6c487e5e17abe398d8e49531a8e61da9ad339f060f539a6a93d66d` |
| worker.js | `66b90161ab8af362664cb842a1c7b09e36153c41c749b13fb9fb55a0cfe7a41f` |

## Previous v4 deployment

The owner confirmed sign-in on the first release. [fa47647](https://github.com/kimdat546/infrastructure/commit/fa47647a322bb4b5cd68d2160e6e82899bdd64b8) introduced the v3 provider snapshot. [54b881c](https://github.com/kimdat546/infrastructure/commit/54b881c75b343520ae4550b752d3fef433ec8bd6) adds Workers analytics to Compute and FinOps. The prior release had these SHA-256 values.

| Module | SHA-256 |
|---|---|
| api.wasm | `e3dbdc4a0f8fd636fadccb5bffe4d866deac6d837222ed76ccbac44c70e08368` |
| assets.js | `56f3f244f1dba2bfc97c178c8aed41f584b8d7c63e0c9d788eff8e43e40aa16f` |
| worker.js | `1c5db8ec7b7cc640b6abc5168fd51ca7349a27ee15019dba9bbb7a207138f8dc` |

## Original deployment

Source [b7d4327](https://github.com/kimdat546/infrastructure/commit/b7d432744babed1b8df446f616cefdb31fea3b71) was built and tested locally. The original deployment was downloaded from the Cloudflare API and each raw multipart section matched these SHA-256 values.

| Module | SHA-256 |
|---|---|
| api.wasm | `5d9b38880c1edf41c20dc1c8877a328895e030ff7c9392a824b5af6042078b72` |
| assets.js | `a323a5f72b436fb9219c08889cfaf0089f40bbabd7e253e75492d19da503108c` |
| worker.js | `9be455905f1717574abfc0209ba347784961e7db7fbbdf1a1160da29355429ee` |

A rebuild may produce different SvelteKit version strings. Verify a deployment against its own reviewed output. Preserve binary bytes when parsing a download. Treating a Wasm multipart field as text corrupts the comparison.

## Dashboard read session

**INFRA-49 owner requirement (not a live configuration check).** Explicitly allow exactly One-time PIN and GitHub, turn Accept all providers off, and retain one owner-only Allow policy with one email condition. The application uses **1 month**, inherited by the policy. The 2026-12-20 snapshot recorded the former configuration with One-time PIN only; duration evidence below remains historical. Recheck both providers and policy before any separately authorized release. No identity provider or session setting changes are part of this patch.

**Duration verified on 2026-12-20 at 00:38 ICT.** Mono's read-only GET of the Dashboard Access application confirmed `session_duration` = `730h` for **1 month**. The exact read ceiling is **730 × 3,600 = 2,628,000 seconds**, with no rounding or extra tolerance. The [policy inherits the application duration](https://developers.cloudflare.com/cloudflare-one/access-controls/access-settings/session-management/#application-session-duration).

**Session verification.** Mono rechecked `session_duration` = `730h` and policy inheritance at 00:52 ICT on 2026-12-20. The [version 13 post-release checks](#previous-7d789e10-deployment) used an existing owner session. Verify a newly issued session when one becomes available naturally. Keep the [M5 production checks](RELEASE.md#dashboard-production-checks) for future releases.

**Before release**, recheck the [Access configuration](#access-configuration-checklist) with existing permissions. Record only the duration, date and conclusion. Never collect assertions, cookies, credentials, identity details or full configuration exports. If the duration is unknown, keep the release on hold. If it differs, stop and update the limit and boundary tests through review.

### Enforcement

- The Dashboard serves read-only GET requests. [Worker authorization](../apps/edge/worker-http.ts) checks the RS256 signature, issuer, single audience, exact owner, subject, application type and integer timestamps on each request. It rejects service identities, future `iat` or `nbf`, expired grants and `exp - iat` above the ceiling. It checks expiry again before returning data. A longer maximum never extends an issued grant.
- [Signed fixtures](../apps/edge/worker-access.test.ts) cover the former seven-day boundary, the verified 730-hour maximum and one second beyond, including an older grant near expiry. [Read tests](../apps/edge/worker-finops.test.ts) check expiry during reads and loss of the assertion on the next request. The billing view lease remains limited to the earlier of grant expiry and 900 seconds. No monthly lease for private evidence.
- Writes remain disabled. Any future sensitive operation must first authorize the request and then call `requireFreshAuth` before side effects. Its age limit stays at 300 seconds inclusive. On 401 `reauth_required`, require full-page reauthentication through Access before a user repeats the action. A recent `iat` alone cannot prove the user completed a new challenge. Verify interactive reauthentication before enabling any write.
- The MCP Worker and native `infra-api` continue to enforce their separate 900-second limit via [mcp_auth](../crates/infra-finops-json/src/mcp_auth.rs). No other session or agent privileges change.

### Lost device and revocation

An unlocked or compromised device can retain access to private data for longer. Protect the device with a screen lock. On loss, the owner should secure the device and mailbox promptly. In Zero Trust, go to **Access controls → Applications**, edit this Dashboard application and use **Revoke existing tokens** to end its active sessions. [Cloudflare's revocation guidance](https://developers.cloudflare.com/cloudflare-one/access-controls/access-settings/session-management/#revoke-user-sessions) also covers user-wide revocation, which affects other apps and requires a separate decision.

Verify that old access is denied and a fresh owner session works. An active identity or SSO session may allow a new sign-in. Access enforces revocation at the edge. The Worker caches only public signing keys for authentication and requires an assertion on every read. It cannot independently detect a revocation mid-request or erase data already displayed.

### Rollback to the seven-day Worker

M5 restores the exact previous verified version and bindings on a failed post-check. For a later manual rollback, use the [apply evidence](RELEASE.md#usage) for that release. Check the active version first. Never roll back to a Git SHA or an older database layout.

A seven-day Worker rejects grants whose **original** lifetime exceeds 604,800 seconds, even near expiry. Automatic rollback must proceed on failure. It may leave owner reads returning 401 while anonymous redirects still pass. For a planned return, first coordinate separate owner approval for a compatible Dashboard session of at most seven days, revoke outstanding long application sessions and obtain a fresh session. If recovery has already occurred, follow the same compatibility steps with the owner. If the owner keeps the month setting, leave Access in place and report any read outage until a reviewed compatible Worker can be restored. Never weaken the owner check, add bypasses or change the global session. Repeat M5 verification and signed-in checks.

## Install as an app (PWA)

Status (2026-12-19): merged in PR #13 and **deployed** with `main` 2ba7cbe as version `f675f850` (see [the version 10 record](#previous-2ba7cbe-deployment)). No Access or DNS setting has changed. Unauthenticated requests for the manifest, service worker and icons get 302 to Access, as designed. Installation on a phone needs an owner session and has not been tested live.

### What ships
- `apps/dashboard/static/manifest.webmanifest`: name *Infrastructure Control Center*, short name *Infra*, `start_url` and `scope` `/`, `display: standalone`, theme `#FBF7EE` and background `#ECE6D8` (DESIGN.md light surface and canvas). The page's `theme-color` meta tags follow light/dark (`#FBF7EE` / `#302B27`) and the in-app theme choice.
- Icons generated in-repo by `apps/dashboard/scripts/generate-icons.ts` (no dependencies, deterministic): `icon-192/512` (any), `maskable-192/512` (opaque, mark inside the safe zone), `apple-touch-icon` (180, opaque) and `favicon-32`. Regenerate with `npm run icons`. `npm run check` fails if the committed PNGs drift from the generator.
- iOS meta tags: `apple-mobile-web-app-capable`, `apple-mobile-web-app-title` *Infra*, status bar style `default` (dark text on the light bar), `viewport-fit=cover`. The layout pads by `env(safe-area-inset-*)` so the notch, rounded corners and home indicator do not cover content. In a normal browser tab these insets are 0, so the browser layout is unchanged.
- Service worker `src/service-worker/index.ts`, served at `/service-worker.js`:
  - Caches only the data-free static shell: hashed `/_app/immutable/*` build files, PWA icons, the manifest and the offline page. The cache is versioned by build (`infra-shell-<version>`). Old `infra-shell-*` caches are deleted on activate.
  - Never caches `/api/*`, route HTML (which renders evidence) or any redirected response. Precaching uses `redirect: 'error'`, so an Access login page can never be stored as a shell file.
  - Navigations always go to the network. When the network fails, the worker shows `/offline.html`, a static page with no scripts and no data.
  - Expired Access session: on a navigation, the Access redirect goes straight back to the browser, which follows it as a full-page navigation to the login page. On an API read, the worker observes the redirect instead of following it. It returns `401 {"error":"access_session_expired"}` and tells the page, which reloads once so that Access can show its login. The reload is rate-limited to once per minute, so a persistent denial cannot loop. The page keeps its *Access denied* state instead.
  - Updates: a new worker installs and waits. The page shows *New version available · Reload*. Only that button sends `SKIP_WAITING` and reloads the page. The page checks for updates whenever the app returns to the foreground.
- Headers (Worker `apps/edge/worker-http.ts`, and the local `infra-api` mirror):
  - Every response keeps `frame-ancestors 'none'`, `nosniff`, `no-referrer` and `DENY`.
  - HTML also allows `worker-src 'self'; manifest-src 'self'`. SvelteKit's hash-based meta CSP adds `manifest-src 'self'; worker-src 'self'` as well.
  - `/service-worker.js` is served `private, no-cache` with its own policy `default-src 'none'; connect-src 'self'`.
  - All other static and API responses stay `private, no-store`. Cache Storage ignores HTTP caching, so `no-store` does not stop the worker's explicit shell precache.

### Access compatibility
- The manifest is linked with `crossorigin="use-credentials"`, so the browser sends the `CF_Authorization` cookie and Access lets it through like any page request. The worker script, its update checks and the icons are same-origin requests that carry the cookie by default.
- **Fallback owner step, only if a browser still fails to load the manifest or icons, or to register the worker behind Access** (symptoms: no install prompt, or *Manifest: Line: 1, column: 1, Syntax error* because the Access login HTML was returned). In Zero Trust → Access → Applications, add a separate self-hosted application, or a policy with action **Bypass**, whose destinations are only `infra.hypercoding.dev/manifest.webmanifest`, `infra.hypercoding.dev/service-worker.js` and `infra.hypercoding.dev/icons/*`. These files contain no data.
  - Keep the main app, its owner-email Allow policy and every other path unchanged. Never bypass `/`, `/_app/*` or `/api/*`.
  - Bypassed requests carry no Access JWT, so the current Worker returns 401 for them. A small, reviewed Worker change that serves exactly those public paths without the JWT would have to ship with the bypass.
  - The agent makes neither change. Both are owner decisions.

### Install on a phone
- **iPhone/iPad (Safari):** open `https://infra.hypercoding.dev`, sign in through Access, then tap **Share → Add to Home Screen → Add**. The icon is named *Infra*.
- **Android (Chrome):** open the site, sign in, then tap **⋮ → Install app** (or *Add to Home screen → Install*).
- **Separate login inside the app.** An installed app on iOS has its own cookie jar: the Safari sign-in does not carry over, so the first launch shows the Access login again inside the app. Android usually shares Chrome's cookies, but it can also ask again. When the session expires, the app reloads into the Access login automatically (see above).
- Offline, the app opens the offline page (*Đang mất kết nối*) and shows no evidence. *Thử lại* reloads once the connection is back.

### Session length in the installed app
The installed app uses the [same Access session and revocation rules](#dashboard-read-session) as the website. Sign in with One-time PIN or GitHub in the installed app. An API login redirect triggers a rate-limited full-page reauthentication. A Worker 401 can also indicate a lifetime mismatch. Check the release and application settings before attempting another sign-in.

### Later: Web Push
An installed PWA can receive Web Push notifications, including on iOS 16.4+ when the app is installed to the Home Screen. Alerts such as credit thresholds or a failed health check could use this later. That would need VAPID keys (a new secret), a subscription store and a sender, and the free-tier cost would have to be checked. It is new scope and needs separate owner approval.

### Verify (offline)
`cd apps/dashboard && npm run check && npm run build && npm test`. The Playwright file `e2e/pwa.spec.ts` checks:
- the manifest fields and Chromium's manifest parser, plus the link's `crossorigin`;
- the iOS meta tags;
- that the icons are reachable PNGs of the declared sizes, and that maskable and Apple icons are opaque;
- that the worker registers and caches only shell paths (no `/api`, no route HTML);
- the offline page;
- the single re-authentication on an Access redirect, and no second reload within a minute;
- that the update prompt waits for the click and that old caches are cleaned.

`scripts/validate_edge.sh` checks the Worker and `infra-api` headers and the bytes of each PWA file.

## Services evidence API (INFRA-50)

`GET /api/v1/services` is a private, same-origin read behind the existing owner Access assertion, including an expiry recheck before releasing the response. It accepts no query or body. No tokens, identifiers, inventory names, objects, or provider errors are returned. `observed_unix` is the oldest collection time of the four independent source results (Unix seconds), not the time an old cache entry was served. The two fixed expiry dates are not provider observations.

- **Actions:** read the [user billing usage report](https://docs.github.com/en/rest/billing/usage#get-billing-usage-report-for-a-user) for the current UTC month. Accept date-only or exact UTC timestamp rows and normalize the day; accept bare repository names or names qualified by the configured owner, and reject cross-owner names or normalized duplicate keys. Identify each minutes-bearing repository using [repository metadata](https://docs.github.com/en/rest/repos/repos#get-a-repository); count quantities for private repositories and omit public ones. This is the raw sum of minutes, not spend, remaining quota, or Linux-equivalent minutes. Metadata proves visibility **at read time** only: changing a repository's visibility during a month can alter classification; this API does not provide historical visibility. An empty report, unresolvable repository, incomplete page, unsupported unit, or invalid period is unknown, not zero. A complete report with only public Actions minutes can yield zero.
- **Shared compute estimate:** `compute_used_usd` sums the reported `grossAmount` for private Actions minute rows (never public runner usage or storage; do not subtract discounts). Decimal digits from the parsed report are added as integers, with a single rounding at the end to at most six decimal places. GitHub documents [included compute](https://docs.github.com/en/billing/concepts/product-billing/github-actions), [cloud sandbox billing](https://docs.github.com/en/billing/concepts/product-billing/cloud-and-local-sandboxes), and [billing SKU identifiers](https://docs.github.com/en/billing/reference/product-and-sku-names); the documented cloud sandbox CPU/memory SKUs and compatible units also count, but stopped-session snapshots do not. Separate product allowances (such as Codespaces or Packages) and AI-credit SKUs do not count. Ambiguous additional compute or an unrepresentable amount makes only this estimate null when Actions minutes remain valid. This is an estimate from the usage report, not a balance or remaining-quota value reported by GitHub.
- **Allowance:** The independent [authenticated user read](https://docs.github.com/en/rest/users/users#get-the-authenticated-user) validates the account and maps `plan.name` to `compute_included_usd`: Free = 12, Pro = 18. Official [included usage](https://docs.github.com/en/billing/reference/product-usage-included) checked 2026-12-25 ICT defines monthly USD allowances, not fixed minutes; cloud sandbox compute and memory share this value with eligible Actions runners. Unknown plans or a missing/failed plan lookup return a null allowance without invalidating usage. Neither the account profile nor raw plan name is persisted. No minute quota is inferred and neither compute field represents permission to spend.
- **CI:** request the [latest run](https://docs.github.com/en/rest/actions/workflow-runs#list-workflow-runs-for-a-workflow) of the existing CI workflow triggered by a push to main (not a PR from a branch also named main). For a completed run, the latest [job completion of that exact attempt](https://docs.github.com/en/rest/actions/workflow-jobs#list-jobs-for-a-workflow-run-attempt) is the finish evidence. This is an approximation of workflow completion, not the run's mutation timestamp. Waiting/queued/in-progress runs have no finish time. Unmapped conclusions (including cancelled or skipped) have no success/failure assertion.
- **Backup:** discover exactly one account through [List Accounts](https://developers.cloudflare.com/api/accounts/methods/list/) and enumerate all pages of [List Objects](https://developers.cloudflare.com/api/r2/objects/methods/list/) in the backup bucket with prefix `recent/`. Only the [production filename pattern](VAULTWARDEN_BACKUP.md) counts; use the maximum R2 `last_modified` for these immutable objects. Test objects and other names do not count. No object content or HEAD is requested. This proves an upload, **not** that a restore succeeded.
- **Operator preflight (no permission changes):** confirm `GH_READ_TOKEN` has user **Plan: read**, **Metadata: read** for all referenced private repositories and **Actions: read** for the monitored CI repository. The authenticated-user endpoint requires no additional permissions for a fine-grained personal access token; classic tokens may need the existing read:user scope for private profile fields. No additional grant is requested. Confirm `CF_READ_TOKEN` can enumerate the one account (for example Account Settings Read, Billing Read or Workers R2 Storage Read) and has an accepted bearer read permission for the target bucket (Workers R2 Storage Read or Workers R2 Storage Bucket Item Read on the list endpoint). S3 access-key pairs are not a substitute for a Cloudflare REST bearer token. No real permission was verified by tests; a denied source remains null. Do not broaden either token automatically.
- **Limits and privacy:** each independent allowlisted projection has its own v3 Worker cache key; monthly usage also keys by UTC month. Fresh successes last at most one hour; failed or partial reads last five minutes, without retries or stale fallback. The independent plan check caches only the documented numeric allowance or null (5 minutes on unresolved/failed lookup). Only allowlisted numbers and CI state enter those caches. Browser responses are private/no-store. One refresh makes at most 30 provider GETs: 1 billing + 14 repo metadata + 1 authenticated-user read, 1 CI + 4 job pages, 1 account + 8 object pages. Counting 4 cache reads, 4 writes and 1 Access cert fetch gives at most 39 subrequests. The shared bounded client enforces 8 seconds/call, 25 seconds in total and 4 MiB/response. Incomplete evidence at a cap is null, not a partial sum or best-so-far backup.

## Trust boundaries

- One self-hosted Access application protects the exact hostname, API and assets. Follow the [Access configuration checklist](#access-configuration-checklist) and [Dashboard read session](#dashboard-read-session) limits. Keep Access authoritative on every request.
- The TypeScript Worker checks HTTPS origin, Host, optional Origin, a single signed application assertion, issuer, audience, owner, type, subject and timestamps. Web Crypto verifies RS256. Only the fixed team issuer supplies public keys. Fetches reject redirects, time out at 5 seconds, cap the body at 64 KiB and expire cached keys after 5 minutes. Unknown key IDs are denied until refresh. No JWT, cookie, identity or provider response is logged by the application. Only GET without body or query is accepted. HTML, assets and API responses use no-store.
- Rust in `crates/infra-edge` generates the session and core dashboard API responses. A new Wasm instance owns each response's memory and is discarded after the bytes are copied. No user-provided pointers or shared mutable request state. The API hardcodes job denial, unknown invoice and incomplete quota. Outbound requests from the Worker: the public Access signing-key endpoint, plus the read-only provider APIs `api.cloudflare.com` and `api.github.com` for [live data](#live-provider-data-option-a) (no redirects followed, bounded bodies and timeouts).
- `ISSUER`, `AUDIENCE` and `OWNER` are inherited secret text bindings. The legacy `STORAGE` binding may still exist; this candidate never reads it. `CF_READ_TOKEN` and `GH_READ_TOKEN` are read-only provider tokens (secret text). `MACHINES` is the telemetry D1 binding (read only by the Worker code). `HISTORY` is no longer bound after the live data release. Never copy binding values or private rows into Git, logs or builds.
- `infra-api` on Linux is separate. Default mode takes an expiring trusted public JWKS file. Explicit `INFRA_ACCESS_JWKS_MODE=https` excludes file settings, uses a fixed HTTPS GET via system curl and refreshes every 300 seconds, retrying after 60 seconds on failure. No failed refresh extends the 900-second key expiry. It verifies assertions with the shared `mcp_auth` verifier, which keeps the MCP 15-minute lifetime cap, so this loopback origin rejects both week-long and month-long assertions. This native process is not part of the Worker deployment.

## Reproduce locally

Use Node 24, Rust stable with rustfmt and Clippy, the cached
`wasm32-unknown-unknown` target, the locked dashboard dependencies and a
compatible Playwright Chromium. The owner reported the eight-route Worker
check working on Mac with Miniflare **3**; the earlier v4 setup is historical
and did not work in that Mac runner. No Miniflare or browser binary ships
with the Worker.

Set `INFRA_EDGE_QA_RUNNER` to the **already provisioned** separate directory
that contains `package.json`, its genuine npm `package-lock.json` (v2/v3),
and matching `node_modules`. Use the known-working local Miniflare 3 prefix,
not a global install or `NODE_PATH`. Miniflare 3, workerd and the
platform-specific executable package must be present at the exact versions
in that lock, with HTTPS tarball locations and SHA-512 integrity metadata.
The preflight rejects missing source or integrity, a different installed
version, another platform's binary, or `MINIFLARE_WORKERD_PATH` overrides. It
prints exact versions and the lock SHA-256; retain that same externally
reviewed lock and hash to reproduce a run. No implicit install or fetch.
If the runner is unavailable, stop with the preflight error and prepare it
separately from the approved locked cache. Do not use an unlocked substitute.

```sh
set -eu
export INFRA_EDGE_QA_RUNNER="/absolute/path/to/prepared-miniflare3-prefix"
node apps/edge/miniflare-qa.ts
node --test apps/edge/miniflare-qa.test.ts apps/telemetry/qa-samples.test.ts
bash scripts/validate_rust_offline.sh
bash apps/dashboard/validate-gallery.sh
bash apps/dashboard/validate-preview.sh
bash apps/dashboard/prepare-demo.sh
(cd apps/dashboard && unset VITE_INFRA_PRIVATE && npm run build && npm test)
bash scripts/validate_edge.sh
```

The edge script performs its own preflight and builds `infra-api` with the
workspace lock and offline flag **before** the native loopback uses
`target/debug/infra-api`. On macOS the receiver receives a signed invented VPS
sample; the Linux-only VPS sampling and Rust-agent signature gate is explicitly
**NOT RUN**, not passed. On Linux, readable `/proc` and real Rust agent signing
are required. The npm workerd package provides a [platform-specific binary
package](https://github.com/cloudflare/workerd/blob/main/npm/lib/node-platform.ts)
for supported Intel/ARM Mac and Linux runners.

The Worker test restores the incoming hostname in a test-only Miniflare wrapper because its local transport substitutes the loopback socket address. The release contains only the three modules above. The wrapper, keys and fake inventory never ship. Tests inject short-lived signed fixtures and simulate the public JWKS endpoint, including redirects, oversized input and duplicate keys.

### M2 defensive and dependency review (offline)

Review base: `04e9e727cc3d30d125dfafa04abe11d01af88178`. The owner verified the
synthetic Rust/Workerd/Chromium smoke on Mac at that base. The later defensive
changes need a fresh prepared-Mac run; no hosted Access or billing was tested.

- The Worker verifies the owner, issuer, audience, app type and signed lease
  before reading. It now rechecks expiry before returning any private read,
  including inventory-only and supplemental routes, and returns a generic
  no-store denial if the lease ended while waiting. This adds no route, scopes
  or credential handling. Positive and expired cases used local fixtures only.
- At this historical review base the production entry had no FinOps input binding; the optional route view was
  negotiated and tested with a synthetic callback only. The trusted test
  binding and verified grant determine account, calendar month and expiry;
  the DTO and opt-in header do not authenticate. The bridge allows a strict,
  bounded inventory/summary shape and denies or withholds inconsistent evidence.
- The private client uses same-origin, no-store requests, verifies the optional
  no-store response, and does not persist the Billing view in browser storage.
  It clears in-memory evidence on denied refresh or observed lease expiry and
  rechecks on restored pages. Plain inventory has no client-side lease; prior
  display is not proof of a current session or immediate browser-side logout.
- At the base, the dashboard lock listed 83 npm packages (all dev-labelled):
  all had npm registry HTTPS resolutions and SHA-512 integrity, with no link
  entries. All eight exact direct versions matched the manifest and lock. The
  optional `fsevents` entry declares an install script. Dev labels describe
  installation, not which code is included in generated frontend assets.
  The workspace Cargo lock had 75 entries, including 70 crates.io sources
  with checksums and no Git dependency source. Neither lock was changed.
- The Miniflare/workerd runner is external and test-only. The gate checks local
  lock metadata, exact installed package names/versions, the matching platform
  binary and local resolution, not the contents of each installed file. Keep the
  prepared runner sourced from the reviewed lock/cache; matching metadata is
  not a proof of tarball integrity or the trustworthiness of installed code.

Offline lock inspection is not a vulnerability/advisory, license or installed
dependency audit. Current advisory coverage, real Access configuration, cache
and revocation behavior, staging and the real source remain separate acceptance
gates. No package was installed or updated; no provider, deployment, staging or
trial action is authorized by this review.

```sh
node --test apps/edge/worker-finops.test.ts apps/dashboard/tests/github-billing.test.ts apps/edge/miniflare-qa.test.ts
bash scripts/validate_edge.sh
```

The first command passed locally (19 cases). Run the second on the already
prepared Mac with the previously reviewed runner; it was not run on the
review host, which lacked its build and browser dependencies.

## Deployment, acceptance and recovery

The dedicated Worker is `infra-dashboard`. Complete the [Access configuration checklist](#access-configuration-checklist) first. Use only the verified account and exact hostname. Before modifying a release, re-read the current Access policy, allowed IdPs, Worker version, secret binding names, route and DNS. Stop on drift or an unrelated target. Keep the existing apex, wildcard and other apps untouched. Preserve the last known good version and binding configuration. Upload only the reviewed modules with ES module entrypoint worker.js and compatibility date 2026-07-30. Never publish the demo. Disable workers.dev, previews and alternate routes. Verify the Access policy before routing traffic. Keep Access in place throughout recovery.

After an authorized release, run M5 verify and confirm the deployed version and module hashes. In an authorized owner session check the single Overview with v6 evidence, each of the three machine detail pages, and the legacy and canonical redirects. Confirm both machine APIs succeed, the services row marks unavailable evidence as Chưa rõ, and the 5-minute visible-only update and one-time stale snapshot retry behave as specified. Record only sanitized results. Do not clear live caches.

Historical unauthenticated checks returned HTTP 302 to the expected Access login for all eight routes, six API paths, one JS module and one CSS file. The login page returned 200 and showed an email form. The owner confirmed the initial login. Authenticated production checks after the updates remain separate from the signed local tests. Check Overview for a dated snapshot and unknown evidence when the relevant provider data is missing. A genuine session is required. Never ask for a code, assertion or cookie. Verify session loss, denial for other accounts and absence of cross-user cache leakage before broadening functionality.

If acceptance fails, keep the owner-only gate and revert the dedicated Worker to a verified compatible version. Follow the [seven-day rollback constraints](#rollback-to-the-seven-day-worker). Restore the prior verified dashboard version with its matching bindings (before the live data release that includes the `HISTORY` binding; the table is kept until the owner-confirmed cleanup step). For the live data release itself, a failed refresh needs no data correction: fix the token permission and the next request refreshes. Repeat the live checks. Serve a fail-closed maintenance response on the same guarded hostname if necessary. Removing the exact DNS record can expose the old wildcard destination. Do not remove Access or change the wildcard as a shortcut. The [rollback drill](RELEASE.md#staging-evidence) covered staging only.

References include [Access token validation](https://developers.cloudflare.com/cloudflare-one/access-controls/applications/http-apps/authorization-cookie/validating-json/), [application claims](https://developers.cloudflare.com/cloudflare-one/access-controls/applications/http-apps/authorization-cookie/application-token/) and [Worker modules](https://developers.cloudflare.com/workers/wrangler/bundling/).


### GitHub monthly usage in the owner FinOps view

A plain inventory v6 read never fetches personal usage. Previously the release
had no monthly reader at all; the signed synthetic bridge was test-only. With
the exact `finops-v1` negotiation, after verifying the owner and the v6
inventory, the Worker makes one GET for the **current UTC year/month** to the
personal [GitHub usage summary endpoint](https://docs.github.com/en/rest/billing/usage#get-billing-usage-summary-for-a-user).
Existing `GH_READ_TOKEN` only. Fine-grained tokens need **Plan: read**; this
scope has **not** been verified on the deployed token. No detail endpoint,
redirect, pagination or retry. Headers must arrive within 5 s; total deadline
10 s, streaming body limit 1 MiB. The same Rust verifier used by the CLI
projects provider-reported gross, discounts and net. Quantities and currency
are distinct: the summary does not report a currency field, so the UI
shows no currency symbol. Usage is neither an invoice nor available credit.

The source candidate flags row-level arithmetic disagreement without changing
the provider’s gross, discount or net. This display does not relax the full
collector’s coverage or spending checks. The v2 cache key excludes older DTOs.
Validated summaries and permission denials are cached for up to one hour;
`invalid_summary`, `timeout` and `provider_unavailable` for up to five minutes in a
Worker-internal, UTC-month-specific cache entry. No raw body, credentials or
per-repository detail is logged or cached. Private HTTP responses remain
`no-store`; leases end by owner expiry, 15 minutes or next UTC month, whichever
is earliest. A denied response is not retried; missing/invalid rows, new-month
gaps, timeouts and upstream failures show **Unknown** with a fixed reason
instead of zero or the previous month. Other inventory reads are unchanged.
See the [owner-reported December usage on version 14](#previous-078f3acb-deployment).
That dashboard read does not validate the separate Actions billing collector.
