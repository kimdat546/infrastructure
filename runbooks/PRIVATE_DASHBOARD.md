# Private dashboard on Cloudflare Workers

## Release of 2026-12-18 ICT

[infra.hypercoding.dev](https://infra.hypercoding.dev) serves the private SvelteKit build and same-origin Rust WebAssembly API from one Worker. The previous [loopback origin](PRIVATE_STATIC_ACCEPTANCE.md) remains an independent local option. No VPS or Tunnel is needed to serve the dashboard. Private machines remain disconnected. The dashboard has no cron trigger. From the [live data release](#live-provider-data-option-a) on, the Worker reads Cloudflare and GitHub itself with read-only tokens and caches the result for one hour; the operator refresh path and the D1 `observations` table are retired.

## Current deployment

Deployed 2026-12-19 09:32 UTC (16:32 ICT) by the agent under the owner's "deploy đi" (15:46 ICT), which covered this Worker's live-data release (PR #17) together with the telemetry v2 migration and receiver (PR #18). Source is `main` at [9c1f762](https://github.com/kimdat546/infrastructure/commit/9c1f762). Worker version **`6266af44-b409-4b28-98f6-cec5f1a27896`** (number 11, tag `9c1f762`) is active at 100%. It went live 15 s after migration `0002` was applied to `infra-machines` (see [telemetry v2 migration](MACHINE_TELEMETRY.md#telemetry-v2-migration)). The modules downloaded from the API after the deploy are byte-identical to the local build. Status: observed via API. Caveat: `content/v2` ignores `?version=` and returns the **active** deployment (found later by the M5 staging drill, `b0ba659`). Every comparison here was made while the compared version was the one active at 100%, so the result holds. It was re-checked at ~11:05 UTC with `6266af44` still active and the same three digests.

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
- **Live data refresh: not yet observed.** Unauthenticated requests stop at Access, and the agent has no session, so no request has reached the Worker since the deploy. `wrangler tail infra-dashboard` captured no events, and GraphQL showed no `infra-dashboard` invocations after 09:32 UTC. The first owner page load runs the first refresh. Analytics dataset settings read by the agent through its own wrangler OAuth (not the Worker's token): `workersInvocationsAdaptive` enabled, `notOlderThan` 7,776,000 s (90 d) and `maxDuration` 2,764,800 s (32 d). The Worker should therefore show **30 of 30 days**. That is an expectation, not an observation of the Worker.
- **Why `/api` live data is not observed on the Worker:** every request without an Access session stops at Access with 302, the agent has no session (and must not create a service token or change Access), so the Worker's refresh only runs on the owner's first signed-in load. Local probe (2026-12-19 ~09:45 UTC): `collectCloudflare` from the same commit 9c1f762, run on the Mac with the agent's wrangler OAuth token in place of `CF_READ_TOKEN`, against the live Cloudflare API. Result: **success** in 13 calls, all 8 lists complete, GraphQL totals and history, **30 of 30 days retained** (0 unknown). Both billing probes returned denied, but that is the OAuth token's scope. Inventory counts are not recorded here (public repo). This proves the deployed Cloudflare collector works against live data. It does not prove the Worker's own `CF_READ_TOKEN`/`GH_READ_TOKEN` permissions. The GitHub half was not probed, because the agent has no `GH_READ_TOKEN` and does not substitute another credential.
- **Observed 09:49 UTC (Workers analytics, current through 09:47):** `infra-dashboard` received **no request at all after the 09:32 deploy**. That includes the owner's reported load at 16:42 ICT (09:42 UTC), which never reached the Worker; most likely it stopped at the Access login or was a cached PWA shell. A second `wrangler tail` was also empty. So `/api` live data on the Worker has **no result and no error code yet**. The reason is that no signed-in request has reached it. Owner decision 09:50 UTC: the live-data check is **deferred** (a follow-up, not a blocker). **Observed 09:53–10:58 UTC (`wrangler tail` + analytics):** the only request to reach `infra-dashboard` was `GET /_app/version.json` → **200** at 10:27:18 UTC (the PWA update check, 1 subrequest = Access JWKS). So the new Worker accepts a real owner Access session. **No `/api/*` request arrived, so the live refresh has not run, and there is no live-data result and no `live_data_refresh_failed` code.** The reason is that no signed-in Overview load happened in that window. Re-checked through 13:39 UTC (analytics + a 2-hour tail ending 13:05 UTC): still that one request only. Still deferred to the owner.
- **[chờ chủ, deferred] Verify** with [step 4 below](#deploy-and-clean-up-owner-steps). If the API shows *API unavailable*, read the fixed code: `cloudflare:<step>:401/403` means `CF_READ_TOKEN` lacks the read permission for that step (for example `cloudflare:workers:403` needs Workers Scripts Read). `github:user:401` or `github:repos:403` means `GH_READ_TOKEN` needs Metadata read on all repositories and Plan read. The agent does not change tokens.

The dashboard adds four read-only endpoints behind the same origin, Access and assertion checks. All reject query parameters and non-GET methods. No extra module was added. Rolldown bundles the shared validators into the Worker entry point while the separate receiver runs on its own exact hostname.

| Endpoint | Source and limits |
|---|---|
| /api/v1/activity | The latest live reading only: collection time plus the account's Workers request/error estimate since UTC midnight (from the cached live record). Cumulative daily readings must never be summed across the same UTC day. |
| /api/v1/storage | Seven complete UTC days of D1 rows read, rows written and R2 operations. The fixed private STORAGE binding contains only aggregate numbers. |
| /api/v1/audit | Latest 20 validated device reports from MACHINES, newest receipt first. |
| /api/v1/machines | MACHINES is bound. Validates at most three latest readings. The browser can preview local files independently. See [machine telemetry](MACHINE_TELEMETRY.md). |

To refresh the separate storage snapshot, use the [read-only query](../apps/edge/storage.graphql). Match the response account ID and require seven distinct dates for each dataset. Use midnight today UTC as the exclusive R2 end, midnight seven days earlier inclusive as the start, and the matching inclusive D1 calendar dates through yesterday. Join by date, never by array position. Validate seven sorted [UTC day Unix seconds, D1 rows read, D1 rows written, R2 operations] tuples with storageDays before updating STORAGE in a reviewed Worker version. Missing data must remain unknown. The operator trial does not change this binding.

The owner reports Workers Free. The [documented Workers reference](https://developers.cloudflare.com/workers/platform/limits/) is 100,000 requests per day, resetting at midnight UTC. The v6 Rust API compares only the account's intra-day request estimate to that reference. Dashboard requests are already included. Subrequests are a separate metric. The highest reached threshold from the cost policy is surfaced at 70%, 90% or 100%. Previous UTC days are labeled past even before the 24-hour stale boundary. The UI presents the collection cutoff. No projection, verified remaining balance, external notifications or spending authorization follows from this comparison.

Overview, Compute and FinOps show 30 or 7 complete UTC days. The selected metric controls the total, daily bars and previous-week comparison. A zero comparison baseline displays its raw value. Current-day traffic stays in a separate partial window. Neither series authorizes spending. Charts use aggregate estimates across the account. No invoice is inferred from request counts.

## Live provider data (option A)

Status (2026-12-19): merged (PR #17) and **deployed** 09:32 UTC as version `6266af44` without the `HISTORY` binding (see [Current deployment](#current-deployment)). No table dropped; `infra-dashboard-history` untouched. Owner decision 2026-12-19 ("option A"): the dashboard Worker fetches its own data with read-only tokens instead of the owner-run operator writing snapshots to D1 (manual refreshes and screenshots were too painful).

### How it works
- Code: [`apps/edge/live.ts`](../apps/edge/live.ts) (collection, limits, cache), [`apps/edge/worker-data.ts`](../apps/edge/worker-data.ts) (Rust/Wasm validation and rendering), tests in [`apps/edge/live.test.ts`](../apps/edge/live.test.ts) and the Miniflare suite [`apps/edge/test.ts`](../apps/edge/test.ts).
- Secrets on Worker `infra-dashboard` (owner reports both are already set): `CF_READ_TOKEN` (Cloudflare API token, read-only: Account Analytics, Workers Scripts, D1, R2, Access Apps and Policies, Cloudflare Tunnel, Billing, Zone, Zone Analytics; one account) and `GH_READ_TOKEN` (GitHub fine-grained token: Metadata read on all repositories + Plan read). Tokens are read only from `env`, sent only in the `Authorization` header to `api.cloudflare.com` / `api.github.com`, and never logged, cached or returned. Failure logs carry a fixed code only, for example `live_data_refresh_failed cloudflare:workers:401`.
- Each refresh reads (at most 30 provider subrequests; Workers Free allows 50 per invocation including the Access certs fetch and Cache API calls):
  - Cloudflare `GET /accounts` (exactly one account, else fail), then the eight lists of the old collector: Workers scripts (must include `infra-dashboard`), Pages projects, D1 databases, R2 buckets, zones of that account, Access apps, non-deleted Tunnels, subscriptions. Each must be one complete page (same completeness rules as before).
  - Billing probes `billing/usage` and `billing/credits`: readable / denied (403) / unknown. No amounts.
  - GraphQL `workersInvocationsAdaptive`: today from UTC midnight to the last complete minute (account and `infra-dashboard`), the dataset's `settings` (`notOlderThan`, `maxDuration`), then the daily series clamped to what those limits allow.
  - GitHub `GET /user` (login must be `kimdat546`) and `GET /user/repos?affiliation=owner` (≤10 pages of 100). Only repositories whose `owner.login` is `kimdat546` are counted; collaborator and organization repositories are ignored. The `infrastructure` repository must be present.
- Each call times out after 8 s; a refresh has a 25 s budget; bodies are capped at 4 MiB. Any error, missing scope, truncated list or GraphQL error fails the **whole** refresh: nothing partial is stored.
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
   `npx wrangler d1 execute infra-dashboard-history --remote --json --command "SELECT observed, inventory, days FROM observations ORDER BY observed" > reports/dashboard-observations-export-2026-12.json`
   Check that the file has 3 rows and contains only numbers, then commit it on a branch through a PR. (The repository is temporarily public: if the owner prefers, keep the file outside Git instead.)
6. **[chờ chủ, xóa dữ liệu — chủ xác nhận]** Only after steps 3–5 succeed: drop the table (`DROP TABLE observations;` on `infra-dashboard-history`) or delete the whole database `infra-dashboard-history`. The agent never runs this. No other service uses that database; do not touch `infra-machines`.

Rollback: redeploy the previous version with its `HISTORY` binding. Until step 6 the table and its rows are unchanged, so the old Worker works again immediately. After step 6 the old version would return 503 (fail closed).

### Retired operator path
`apps/edge/sync/*` (connector bridge, operator, append), `apps/edge/check-inventory.ts`, `apps/edge/append.sql`, `apps/edge/history.sql`, `apps/edge/history.graphql`, `apps/edge/traffic.graphql` and the Rust `prepare-observation` binary were deleted in this change; they are preserved in Git history (last at `2ba7cbe`). The operator also checked the Access application settings before writing; that check is now the manual list in [Access configuration checklist](#access-configuration-checklist). The seven-day operator trial (pinned at `8fb20c6`) must not be run again: it would fail closed on the missing `HISTORY` binding.

### Access configuration checklist
Check in Zero Trust after any Access change (this replaces the retired operator check): exactly one self-hosted application for `infra.hypercoding.dev` with one destination; `allowed_idps` a non-empty, duplicate-free list of existing providers of type one-time PIN and/or GitHub (never empty = "all IdPs"); session duration 15 minutes or 7 days (168 h); HttpOnly cookie on; no OPTIONS preflight bypass; no WARP authentication; exactly one Allow policy with one owner email; the Workers custom domain for that hostname enabled, pointing at `infra-dashboard`, previews off; the workers.dev subdomain and previews off.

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

## Login methods: GitHub with passkey, and email OTP

Status (2026-12-19): proposed. The owner is adding GitHub as a login method and keeping email one-time PIN (OTP) as a fallback. The agent changes no Cloudflare or GitHub configuration. Only the owner performs the steps below, in their own accounts. No secret value goes into Git, chat or logs.

The app's `allowed_idps` must stay a non-empty, duplicate-free list of existing identity providers of type `onetimepin` or `github` (an empty list means "all IdPs"). The former operator check for this was retired with the live data release; use the [Access configuration checklist](#access-configuration-checklist).

The Worker does not depend on the IdP. It verifies the Access application JWT signature, `aud`, `iss`, owner `email`, `type`, `sub` and timestamps with a maximum lifetime of 7 days (`MAX_ACCESS_LIFETIME_SECONDS`, see [Access session length](#access-session-length-7-days-with-fresh-re-auth-for-writes)). These claims are the same for OTP and GitHub logins, so the Worker needs no change and no redeploy.

Owner steps:

1. **Create a GitHub OAuth App** under GitHub → Settings → Developer settings → OAuth Apps → New OAuth App. Homepage URL `https://<team>.cloudflareaccess.com`. Authorization callback URL `https://<team>.cloudflareaccess.com/cdn-cgi/access/callback`, where `<team>` is the Zero Trust team name. Generate a client secret. Copy the client ID and secret directly into the Cloudflare form in step 2. Never paste them anywhere else.
2. **Add the GitHub login method** in Zero Trust → Settings → Authentication → Login methods → Add new → GitHub. Enter the client ID and secret and save. Use **Test** to confirm that the returned identity shows the expected email.
3. **Tick GitHub on the app.** In Zero Trust → Access → Applications → the `infra.hypercoding.dev` app → Login methods, keep one-time PIN ticked and tick GitHub. Do not enable "Accept all available identity providers" because an empty list fails closed. Do not turn on instant auth while OTP remains. Leave the policy, session duration, cookie settings and destinations unchanged.
4. **Match the email.** The allow policy still matches one owner email. Cloudflare takes the email from GitHub's **primary verified** email, so it must equal the allowed owner email exactly. Otherwise Access denies the GitHub login, and that denial is the correct result.
5. **Enable a passkey on GitHub** under Settings → Password and authentication → Passkeys, and keep 2FA on. The passkey protects the GitHub sign-in. Access only sees the resulting GitHub identity.
6. **Verify.** Use a private window to sign in through GitHub and load Overview. Confirm that OTP still works. Confirm that a GitHub account with a different primary email is denied. Then walk through the [Access configuration checklist](#access-configuration-checklist).
7. **Later, optionally remove OTP.** Untick one-time PIN on the app once GitHub logins have worked reliably. The check accepts GitHub as the only IdP. Keep a recovery route in mind: losing the GitHub account or passkey then locks out the dashboard until the owner restores OTP in the Zero Trust dashboard. Do not delete the account-level OTP provider while other Access apps use it.

Rollback: untick GitHub on the app. OTP keeps working. No Worker, DNS or D1 change is involved.

## Access session length: 7 days with fresh re-auth for writes

Status (2026-12-19): merged in PR #12 and **deployed** with `main` 2ba7cbe as version `f675f850` (see [Current deployment](#current-deployment)). Session Duration is still 15 minutes; no Access change made. Owner decision: the dashboard Access session becomes 7 days so that the dashboard works as an installed phone PWA. With 15-minute sessions the PWA is unusable. As in zptah, the session is long but sensitive actions require a fresh sign-in.

- **Read routes.** `apps/edge/worker-http.ts` accepts an Access application assertion with `exp - iat` up to `MAX_ACCESS_LIFETIME_SECONDS` = 604800 (7 days). Previously the limit was 900 s. Signature, `iss`, `aud`, owner `email`, `type`, `sub`, `common_name`, `nbf`/`exp`/`iat` and the no-clock-skew rule are unchanged. A private read still withholds its bytes if the assertion expires while the read is pending.
- **Billing lease.** The synthetic `github_billing_view` lease stays capped at 15 minutes, even with a 7-day session.
- **Fresh re-auth helper.** `requireFreshAuth(grant)` returns `null` only when the verified `iat` is at most `FRESH_AUTH_MAX_AGE_SECONDS` = 300 s old. Otherwise it returns 401 `{"error":"reauth_required","reason":"access_login_older_than_max_age","max_age_seconds":300}` with `no-store`. No route uses it yet because the dashboard is read-only. Every future write route (M3 dispatch, deploy, any mutation) must call it right after `authorize` and before any side effect. On `reauth_required` the UI must not retry with `fetch`. It must do a full-page navigation through Access so the owner signs in again: first the same-origin `/cdn-cgi/access/logout`, then the original page, which Access redirects to login. After that the owner repeats the action within 5 minutes.
- **Caveat (unknown, verify live before the first write route).** A fresh `iat` proves that Access issued a new application token. It does not prove that the IdP prompted again. If the account-wide Access session is still valid, Access may issue a new application token silently. Before relying on step-up for a write route, check on the live app that logout + login really asks for OTP/GitHub, or shorten the global session.
- **Unchanged.** The MCP Worker and `mcp_auth.rs` keep the 15-minute assertion limit (see [MCP multi-client](MCP_MULTI_CLIENT.md)). The native `infra-api` origin uses that verifier too.

Owner steps (order matters):

1. **[agent, done in source]** The PR with the 7-day Worker passes CI.
2. **[done 2026-12-19 08:50 UTC, agent, owner-approved]** Merged (PR #12) and deployed as version `f675f850-06e3-4e24-b21b-717cdd38506c` at 100%. Active digests match the reviewed build and unauthenticated requests still get 302 to Access. **[chờ chủ]** Confirm once that sign-in still works with the current 15-minute session.
3. **[done 2026-12-19 ~16:05 ICT, agent via the Zero Trust dashboard, owner-requested]** Session Duration set to **1 week** (`168h`) and saved. The owner then added a GitHub identity provider (GitHub OAuth app, callback `https://kimdat546.cloudflareaccess.com/cdn-cgi/access/callback`) and the app now allows One-time PIN and GitHub. Policy, cookies and destinations unchanged.
4. **[done 2026-12-19]** The owner signed in with GitHub on iPhone and reached the dashboard. Known iOS quirk: after GitHub the PWA/Safari context can show Cloudflare's *Invalid login session* page because the login-state cookie lives in a different browsing context; tapping *URL of your application* continues signed in. Use One-time PIN inside the installed PWA to avoid it.

Rollback: set Session Duration back to 15 minutes first. The new Worker accepts both values. Only then roll back the Worker, if needed. Rolling back the Worker while 7-day sessions are live returns 401 until the session is shortened again.

## Install as an app (PWA)

Status (2026-12-19): merged in PR #13 and **deployed** with `main` 2ba7cbe as version `f675f850` (see [Current deployment](#current-deployment)). No Access or DNS setting has changed. Unauthenticated requests for the manifest, service worker and icons get 302 to Access, as designed. Installation on a phone needs an owner session and has not been tested live.

### What ships
- `apps/dashboard/static/manifest.webmanifest`: name *Infrastructure Control Center*, short name *Infra*, `start_url` and `scope` `/`, `display: standalone`, theme `#F7F6EE` and background `#E2E4D8` (DESIGN.md light surface and canvas). The page's `theme-color` meta tags follow light/dark (`#F7F6EE` / `#292C27`) and the in-app theme choice.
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
- Offline, the app opens the offline page (*You're offline*) and shows no evidence. *Try again* reloads once the connection is back.

### Session length in the installed app
The owner decided on a 7-day dashboard Access session ([section above](#access-session-length-7-days-with-fresh-re-auth-for-writes), PR #12). The Worker accepting it was deployed on 2026-12-19 (version `f675f850`). Session Duration is the remaining owner step. Until both steps are done, the session lasts about 15 minutes. In the installed app that means frequent re-logins, and with email OTP each one needs a new code.
- Recommended in any case: GitHub login with a passkey (see *Login methods* above). Re-login is then one tap plus Face ID / fingerprint.
- The service worker handles expiry the same way for 15-minute and 7-day sessions: Access redirect → one full-page navigation to the login inside the app.
- `requireFreshAuth` (`401 reauth_required`) is reserved for future write routes. The service worker does not handle it today. When the first write route ships, its UI must turn that response into a full-page navigation through Access, as that section describes.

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

## Trust boundaries

- A dedicated self-hosted Access application covers only the exact hostname, including the API and all assets. One allow policy uses the same single owner email as the existing Infrastructure policy. Allowed IdPs are a non-empty subset of {one-time PIN, GitHub}; see [Login methods](#login-methods-github-with-passkey-and-email-otp). Application sessions last 15 minutes today; the owner decided on 7 days (2026-12-19), applied only after the Worker that accepts it is deployed, see [Access session length](#access-session-length-7-days-with-fresh-re-auth-for-writes). The HttpOnly attribute is enabled. No bypass, wildcard, public preview or workers.dev URL is enabled for this service.
- The TypeScript Worker checks HTTPS origin, Host, optional Origin, a single signed application assertion, issuer, audience, owner, type, subject and timestamps. Web Crypto verifies RS256. Only the fixed team issuer supplies public keys. Fetches reject redirects, time out at 5 seconds, cap the body at 64 KiB and expire cached keys after 5 minutes. Unknown key IDs are denied until refresh. No JWT, cookie, identity or provider response is logged by the application. Only GET without body or query is accepted. HTML, assets and API responses use no-store.
- Rust in `crates/infra-edge` generates the session and core dashboard API responses. A new Wasm instance owns each response's memory and is discarded after the bytes are copied. No user-provided pointers or shared mutable request state. The API hardcodes job denial, unknown invoice and incomplete quota. Outbound requests from the Worker: the public Access signing-key endpoint, plus the read-only provider APIs `api.cloudflare.com` and `api.github.com` for [live data](#live-provider-data-option-a) (no redirects followed, bounded bodies and timeouts).
- `ISSUER`, `AUDIENCE` and `OWNER` are inherited secret text bindings. `STORAGE` holds aggregate data as secret text. `CF_READ_TOKEN` and `GH_READ_TOKEN` are read-only provider tokens (secret text). `MACHINES` is the telemetry D1 binding (read only by the Worker code). `HISTORY` is no longer bound after the live data release. Never copy binding values or private rows into Git, logs or builds.
- `infra-api` on Linux is separate. Default mode takes an expiring trusted public JWKS file. Explicit `INFRA_ACCESS_JWKS_MODE=https` excludes file settings, uses a fixed HTTPS GET via system curl and refreshes every 300 seconds, retrying after 60 seconds on failure. No failed refresh extends the 900-second key expiry. It verifies assertions with the shared `mcp_auth` verifier, which keeps the MCP 15-minute lifetime cap, so this loopback origin does not accept 7-day dashboard sessions. This native process is not part of the Worker deployment.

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
- The production entry has no FinOps input binding; the optional route view is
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

The dedicated Worker is `infra-dashboard`. Use only the verified account and exact hostname. Before modifying a release, re-read the current Access policy, allowed IdPs, Worker version, secret binding names, route and DNS. Stop on drift or an unrelated target. Keep the existing apex, wildcard and other apps untouched. Preserve the last known good version and binding configuration. Upload only the reviewed modules with ES module entrypoint worker.js and compatibility date 2026-07-30. Never publish the demo. Disable workers.dev, previews and alternate routes. Verify the Access policy before routing traffic. Keep Access in place throughout recovery.

Live unauthenticated checks returned HTTP 302 to the expected Access login for all eight routes, six API paths, one JS module and one CSS file. The login page returned 200 and showed an email form. The owner confirmed the initial login. Authenticated production checks after the updates remain separate from the signed local tests. Check Overview for a dated snapshot and FinOps for unknown invoice. A genuine session is required. Never ask for a code, assertion or cookie. Verify session loss, denial for other accounts and absence of cross-user cache leakage before broadening functionality.

If acceptance fails, keep the owner-only gate and revert the dedicated Worker to a verified compatible version. Restore the prior verified dashboard version with its matching bindings (before the live data release that includes the `HISTORY` binding; the table is kept until the owner-confirmed cleanup step). For the live data release itself, a failed refresh needs no data correction: fix the token permission and the next request refreshes. Repeat the live checks. Serve a fail-closed maintenance response on the same guarded hostname if necessary. Removing the exact DNS record can expose the old wildcard destination. Do not remove Access or change the wildcard as a shortcut. No rollback drill has been performed.

References include [Access token validation](https://developers.cloudflare.com/cloudflare-one/access-controls/applications/http-apps/authorization-cookie/validating-json/), [application claims](https://developers.cloudflare.com/cloudflare-one/access-controls/applications/http-apps/authorization-cookie/application-token/) and [Worker modules](https://developers.cloudflare.com/workers/wrangler/bundling/).
