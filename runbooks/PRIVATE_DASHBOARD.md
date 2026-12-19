# Private dashboard on Cloudflare Workers

## Release of 2026-12-18 ICT

[infra.hypercoding.dev](https://infra.hypercoding.dev) serves the private SvelteKit build and same-origin Rust WebAssembly API from one Worker. The previous [loopback origin](PRIVATE_STATIC_ACCEPTANCE.md) remains an independent local option. No VPS or Tunnel is needed to serve the dashboard. Private machines remain disconnected. The dashboard has no cron trigger or provider API tokens. A separate operator handles refreshes.

## Current deployment

Deployed 2026-12-19 08:50 UTC (15:50 ICT) by the agent, after the owner said "deploy đi" at 15:46 ICT for this Worker only. Source is `main` at [2ba7cbe](https://github.com/kimdat546/infrastructure/commit/2ba7cbe), which includes PR #12 (7-day Access JWT limit) and PR #13 (PWA). Worker version **`f675f850-06e3-4e24-b21b-717cdd38506c`** (number 10, tag `2ba7cbe`) is active at 100%. The modules downloaded from the API after the deploy are byte-identical to the local build. Status: observed via API.

| Module | Bytes | SHA-256 |
|---|---|---|
| api.wasm | 132018 | `2ac6068e63891d06c35cb8b9ed1a90e48dd201bb4c3e91b2da56824986c8cf92` |
| assets.js | 270186 | `742377035348b7e4e9c982ab7c79cdc449417f26f3fdc8d737fe230087275689` |
| worker.js | 28414 | `e783bab51d7b846ce87666271887e9670b25cc2237833ce53c8b645aae0adbc9` |

`assets.js` packages 42 files: 8 route pages, the `_app` build, the manifest, the service worker, the offline page and CSS, and the icons. The release is still three modules with the ES module entry `worker.js`.

- **Rollback target:** version `2d835858-9374-48e7-ab57-2056dc06a099` (number 9). It serves the `b796167` modules (digests under [Previous b796167 deployment](#previous-b796167-deployment)) with the same bindings. It was created by `wrangler secret` at 08:38 UTC the same day. Roll back with `wrangler versions deploy 2d835858-9374-48e7-ab57-2056dc06a099@100% --name infra-dashboard`. **If Session Duration has already been set to 7 days, first set it back to 15 minutes** (see [Access session length](#access-session-length-7-days-with-fresh-re-auth-for-writes)).
- **How it was uploaded:** `POST /workers/scripts/infra-dashboard/versions` with `main_module` `worker.js`, `compatibility_date` `2026-07-30` and no flags. All 8 bindings were `{"type":"inherit"}`, so no secret value was read or re-entered. Then `wrangler versions deploy <id>@100%`. The new version's bindings and runtime settings are identical to the previous version's (JSON compared).
- **Bindings (names and types only):** D1 `HISTORY` (`infra-dashboard-history`) and D1 `MACHINES`. Secret text `AUDIENCE`, `ISSUER`, `OWNER`, `STORAGE`, `CF_READ_TOKEN` and `GH_READ_TOKEN`. No plain vars. The owner added the last two secrets on 2026-12-19 through `wrangler secret`. No code at `2ba7cbe` reads them. They are inherited unused.
- **Unchanged:** custom domain `infra.hypercoding.dev` (production) is the only domain. There are no zone routes. workers.dev and previews are disabled. `usage_model` is `standard`, logpush is off, and there is no tail consumer, observability setting or placement. No Access, DNS, route, D1 or other Worker change was made.
- **Tests before the upload (macOS, Node 24.24.0):** the dashboard CI job (`prepare-demo`, `check`, `build`, `npm test`) passed 10/10 Playwright tests, including the 6 PWA tests. `scripts/validate_edge.sh` exited 0: signed HTTP covered 8 pages, 24 assets and 2 endpoints, Workerd with Chromium covered all eight routes, and the node tests passed 18/18 and 14/14. The Linux VPS `/proc` gate was **NOT RUN** on macOS, as documented.
- **Live checks without login (after the deploy):** `/`, `/finops/`, `/api/v1/machines`, `/api/v1/session` and `/api/v1/activity` returned **302** to `kimdat546.cloudflareaccess.com/cdn-cgi/access/login/infra.hypercoding.dev`. So did `/manifest.webmanifest`, `/service-worker.js`, `/icons/icon-192.png` and `/offline.html`, and the response body was Cloudflare's 302 page. A bogus `CF_Authorization` cookie, a bogus `Cf-Access-Jwt-Assertion` header and a POST also got 302. The PWA files sit behind Access, as designed. The browser fetches them with the session cookie (`crossorigin="use-credentials"`). The bypass fallback is not needed unless install fails.
- **Not verified by the agent:** an authenticated sign-in. The agent has no session. The owner should open the dashboard once and confirm Overview loads with the current 15-minute session.

The dashboard adds four read-only endpoints behind the same origin, Access and assertion checks. All reject query parameters and non-GET methods. No extra module was added. Rolldown bundles the shared validators into the Worker entry point while the separate receiver runs on its own exact hostname.

| Endpoint | Source and limits |
|---|---|
| /api/v1/activity | The latest eight timestamps and daily Workers request/error estimates in HISTORY. Cumulative daily readings must never be summed across the same UTC day. |
| /api/v1/storage | Seven complete UTC days of D1 rows read, rows written and R2 operations. The fixed private STORAGE binding contains only aggregate numbers. |
| /api/v1/audit | Latest 20 validated device reports from MACHINES, newest receipt first. |
| /api/v1/machines | MACHINES is bound. Validates at most three latest readings. The browser can preview local files independently. See [machine telemetry](MACHINE_TELEMETRY.md). |

To refresh the separate storage snapshot, use the [read-only query](../apps/edge/storage.graphql). Match the response account ID and require seven distinct dates for each dataset. Use midnight today UTC as the exclusive R2 end, midnight seven days earlier inclusive as the start, and the matching inclusive D1 calendar dates through yesterday. Join by date, never by array position. Validate seven sorted [UTC day Unix seconds, D1 rows read, D1 rows written, R2 operations] tuples with storageDays before updating STORAGE in a reviewed Worker version. Missing data must remain unknown. The operator trial does not change this binding.

The owner reports Workers Free. The [documented Workers reference](https://developers.cloudflare.com/workers/platform/limits/) is 100,000 requests per day, resetting at midnight UTC. The v6 Rust API compares only the account's intra-day request estimate to that reference. Dashboard requests are already included. Subrequests are a separate metric. The highest reached threshold from the cost policy is surfaced at 70%, 90% or 100%. Previous UTC days are labeled past even before the 24-hour stale boundary. The UI presents the collection cutoff. No projection, verified remaining balance, external notifications or spending authorization follows from this comparison.

Overview, Compute and FinOps show 30 or 7 complete UTC days. The selected metric controls the total, daily bars and previous-week comparison. A zero comparison baseline displays its raw value. Current-day traffic stays in a separate partial window. Neither series authorizes spending. Charts use aggregate estimates across the account. No invoice is inferred from request counts.

The dedicated `infra-dashboard-history` database contains timestamped observations. The dashboard query selects the latest row by integer primary key after authentication. Activity reads at most eight rows. There is no write route. A D1 binding can support writes, so keep the Worker code limited to the reviewed SELECT. The Worker code uses no provider API tokens (two unused token secrets are bound, see Trust boundaries). The private client requests `application/vnd.infra.inventory.v6+json`. Explicit v5 gets complete days, v4 gets current-day analytics, v3 gets provider aggregates and default v2 gets Cloudflare inventory. Missing or malformed v6 data fails closed without synthetic values.

### Daily trial status

The owner approved one daily refresh for seven days. At setup the external task was active, with the saved prompt, time zone and seven-occurrence limit verified. The first run was pending. Keep exact execution times and account identifiers in the private task. Review each receipt for verified insertion or a specific failure. For an ambiguous outcome inspect the latest D1 timestamp before considering further action. Do not rerun a window, backfill missed runs, change the fixed start or renew the trial automatically. There is no GitHub Actions or Worker schedule to disable.

### Clean-session validation and bounded trial

Use the reviewed [operator revision](https://github.com/kimdat546/infrastructure/commit/8fb20c647591d349268a4ca33f4db5db928f4570) only. Check the immutable Git object and never run code from the current mutable branch in a background task. This operator was tested with Node 24 in a new directory without Rust, npm packages or a prior build. It needs the authenticated GitHub, Vercel and Cloudflare connections plus local Node execution. The operator has no timer. A clock window alone never grants approval to run.

1. Obtain exactly the following files from that commit, preserving repository paths. For a connector checkout compare each source with its Git blob SHA. The only local inputs are public source, a private aggregate and compressed bytes for the checked Wasm.
   - `apps/dashboard/src/lib/private-api.ts`
   - `apps/edge/history.graphql` and `apps/edge/traffic.graphql`
   - `apps/edge/sync/d1-usage.graphql`
   - `apps/edge/sync/bridge.ts`, `operator.ts`, `portable.ts`, `preflight.ts` and `refresh.ts` under the same sync directory.
2. From the checkout root run `node --disable-warning=ExperimentalWarning apps/edge/sync/bridge.ts`. Its output is one ES function expression containing only the reviewed connector functions and queries. Use that function in the restricted connector host. Never concatenate provider responses into executable source. Restrict the injected call function to the four named connector methods in the single-refresh section.
3. Provide the intended owner, team and dedicated database ID as `owner`, `team`, `database`, plus `call` and `execute` as below. For this bridge the validation callback takes an object with `compressed` and `sample`. Send it as a single JSON document on stdin to `node apps/edge/sync/portable.ts`. Return parsed stdout on exit zero only. Keep stderr, raw connector data, aggregates and host IDs out of public logs. Never persist the downloaded module in source control.
4. Omit `trial` for a read-only check. A successful receipt has status `validated`. A separately authorized seven-day trial must use a fixed Unix start second on the hour and an interval of 12 or 24 hours in `trial.start` and `trial.intervalHours`. Keep the same start across all invocations. Set the external scheduler to the matching number of occurrences. Never reset the start automatically. No contact outside the first hour of each slot. The conditional insert rejects another observation in or after the slot, including concurrent updates from another host. No schema changes. A lost acknowledgment requires a read-only investigation.
5. For an approved trial, only `verified` confirms an inserted row with exact read-back. The private receipt includes the UTC-day Workers estimate and errors. Optional D1 telemetry reports `all` and `history` for the UTC date of collection. These are account and subset counts. Never add them. An unavailable second query yields unknown and must never trigger a repeated insert. Only the receipt includes D1 analytics, the existing chart payload stays unchanged.

The operator verifies the dedicated Access configuration, alternate route flags and D1 binding, rejects mixed deployment versions across chunks and pins the Wasm digest of the v6 release in the connector and Node preflight. Review both pins after a change to the API module. Cloudflare connector execution disallows dynamic Wasm compilation, so Node validates the bytes locally. The native path remains available below. To disable a trial pause its external schedule. No Worker, DNS, D1 or Access rollback is needed.

### Run a single refresh

Use the authenticated operator host with the reviewed [connector bridge](../apps/edge/sync/refresh.ts). One invocation covers all three providers. It has no timer. The Worker contains no collector. Browser Refresh evidence reads D1 only.

1. Verify the immutable source, selected account, owner login, Vercel team, active Worker version and exact HISTORY binding. Build the offline adapter and Worker using the validation steps below, including the connector tests. Use the compiled ES2022 module at `target/sync/refresh.js` without bundling or minification. Do not execute code from unreviewed revisions, tool responses or logs.
2. Supply `syncOnce` with `owner`, `team`, the reviewed queries `today` and `history` from the GraphQL files below, and the three callbacks in the table. Omit `database` for validation only. The private host holds credentials. Do not forward one provider's credentials to another.
3. For an authorized append set `database` to the verified dedicated D1 binding ID. The bridge rechecks the database name, ID and Worker settings. It uses one bound conditional insert, then compares every value against the latest row. A successful write returns a timestamp and status `verified`. If the call or acknowledgement fails, inspect the latest row before any retry. A committed insert can outlive a lost response.

| Callback | Operator host contract |
|---|---|
| `call(name,args)` | Allow only github_list_repositories_by_affiliation, vercel_list_projects, vercel_list_deployments and vercel_list_billing_charges. Return normalized connector results and throw on tool errors. |
| `execute(source)` | Pass only the reviewed Cloudflare collection and append functions serialized by this module to the scoped Cloudflare connector. Resolve with the decoded result. |
| `validate(sample)` | Send the compact sample via stdin to `node apps/edge/sync/validate.ts` from the repository root. Require exit 0. Parse the private stdout in memory. This runs Rust and the Wasm and TypeScript preflight. |

The client rejects duplicate GitHub pages and unexpected owners, teams, deployments or accounts. It rejects truncated Cloudflare and Vercel listings, missing traffic periods, expired collection windows and UTC rollover. Missing billing access remains an explicit probe result. No new row is created on collection or validation failure. Never log input or output. The separate limited trial uses the same reviewed provider adapters.

### Snapshot contract and manual recovery

Refresh in the browser reads the stored observation. Use authenticated read-only provider connections during a manual collection, separately from the Worker. Keep all response bodies, identities, private counts and tokens outside Git, build artifacts and logs. Record the start time in Unix seconds. Check account selection and complete pagination before combining results. Reject duplicate IDs, partial pages, contradictory totals or mixed accounts.

Prepare the inventory field as one flat JSON array in this order. Positions start at zero.

| Positions | Contents |
|---|---|
| 0 | Collection start time |
| 1–7 | Cloudflare scripts, Pages projects, D1 databases, R2 buckets, visible zones, Access apps and non-deleted Tunnels |
| 8–10 | Owned GitHub repos visible to the connection, public, private and archived. Archived overlaps the first two groups. |
| 11–14 | Vercel projects, latest production attempt READY, ERROR and no production attempt. Query once per project with target production and limit 1. Remaining statuses count as other. A failed attempt alone does not establish downtime. |
| 15 | Cloudflare subscriptions |
| 16–18 | Cloudflare usage, Cloudflare credits and Vercel current-month cost API outcomes. Use 1 for readable, 0 for the two Cloudflare denials or Vercel costs_not_found respectively, and -1 for unknown. No monetary values. |
| 19–24 | Account requests, errors, subrequests, then the same three for the dashboard Worker |

Run [traffic.graphql](../apps/edge/traffic.graphql) for the verified account from UTC midnight inclusive to the last complete minute boundary exclusive, based on position 0. Require exactly one account with one row per group. Use [history.graphql](../apps/edge/history.graphql) for the preceding 30 UTC days ending at that midnight, exclusive. Check that there are no GraphQL errors, the only accountTag matches the selected account and there are exactly 30 rows. Never substitute zeros for missing intervals.

1. Prepare one private JSON object with `inventory` holding the 25 integers above and `rows` holding the account's ordered `days` array from GraphQL. Never pass provider credentials, account identifiers, log output or project names into the adapter.
2. Build the offline adapter with `cargo build --locked --offline -p infra-edge --bin prepare-observation` and build the reviewed Worker using the validation steps below. Pass the object via stdin to `target/debug/prepare-observation`. The adapter validates dates, totals and freshness within ten minutes. Its stdout is a **private** normalized record. Capture it in memory and pipe a copy into `node apps/edge/check-inventory.ts` to verify all four API versions against the Wasm and frontend. Stop on any failure.
3. On first setup only, initialize a new dedicated empty D1 database with [history.sql](../apps/edge/history.sql). The deployed database is already initialized. Match account, database name and ID to the active HISTORY binding. Never reuse a database from another service.
4. Within ten minutes of collection run [append.sql](../apps/edge/append.sql) with bound parameters in order — observation Unix seconds, compact JSON of the normalized inventory array and compact JSON of the normalized days array. Each daily tuple holds UTC midnight Unix seconds, requests, errors and subrequests. Require one inserted row. A concurrent newer observation or duplicate produces no insert. Read back the latest row and compare every value. Never log the row. Older snapshots remain available for review.
5. Reload the UI. No Worker version or secret change is needed for a data refresh. Invalid input or upstream failure must leave the prior observation in place. The 24-hour stale flag is calculated on each request. No automatic data deletion or paid retention is configured.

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

The operator check in `apps/edge/sync/operator.ts` accepts an app whose `allowed_idps` is a non-empty, duplicate-free list of existing identity providers of type `onetimepin` or `github`. It fails closed on any other type, an id that is missing or ambiguous, and an empty list (which Cloudflare treats as "all IdPs"). The owner-email allow policy check is unchanged. The reviewed operator revision pinned above predates this check and fails closed when GitHub is ticked on the app. Move that pin to the reviewed commit that contains the new check before ticking GitHub, or expect the refresh to stop until then. Stopping is safe: it writes nothing.

The Worker does not depend on the IdP. It verifies the Access application JWT signature, `aud`, `iss`, owner `email`, `type`, `sub` and timestamps with a maximum lifetime of 7 days (`MAX_ACCESS_LIFETIME_SECONDS`, see [Access session length](#access-session-length-7-days-with-fresh-re-auth-for-writes)). These claims are the same for OTP and GitHub logins, so the Worker needs no change and no redeploy.

Owner steps:

1. **Create a GitHub OAuth App** under GitHub → Settings → Developer settings → OAuth Apps → New OAuth App. Homepage URL `https://<team>.cloudflareaccess.com`. Authorization callback URL `https://<team>.cloudflareaccess.com/cdn-cgi/access/callback`, where `<team>` is the Zero Trust team name. Generate a client secret. Copy the client ID and secret directly into the Cloudflare form in step 2. Never paste them anywhere else.
2. **Add the GitHub login method** in Zero Trust → Settings → Authentication → Login methods → Add new → GitHub. Enter the client ID and secret and save. Use **Test** to confirm that the returned identity shows the expected email.
3. **Tick GitHub on the app.** In Zero Trust → Access → Applications → the `infra.hypercoding.dev` app → Login methods, keep one-time PIN ticked and tick GitHub. Do not enable "Accept all available identity providers" because an empty list fails closed. Do not turn on instant auth while OTP remains. Leave the policy, session duration, cookie settings and destinations unchanged.
4. **Match the email.** The allow policy still matches one owner email. Cloudflare takes the email from GitHub's **primary verified** email, so it must equal the allowed owner email exactly. Otherwise Access denies the GitHub login, and that denial is the correct result.
5. **Enable a passkey on GitHub** under Settings → Password and authentication → Passkeys, and keep 2FA on. The passkey protects the GitHub sign-in. Access only sees the resulting GitHub identity.
6. **Verify.** Use a private window to sign in through GitHub and load Overview. Confirm that OTP still works. Confirm that a GitHub account with a different primary email is denied. Then run a read-only operator check (no `trial`). It must reach status `validated`.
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
3. **[chờ chủ — next owner step] Step 2 is done:** in Zero Trust → Access → Applications → `infra.hypercoding.dev` → Session Duration, choose **7 days** (`168h`) and save. Leave policy, IdPs, cookies and destinations unchanged. Do not do this before the deploy: the old Worker rejects any assertion living longer than 900 s, which locks the owner out of the dashboard (every request returns 401).
4. **[chờ chủ] Verify.** Sign in again in a private window and load Overview and the PWA. The operator check (`apps/edge/sync/operator.ts`) now accepts `session_duration` `15m` or `168h` and nothing else. The pinned operator revision only accepts `15m`, so move that pin to a reviewed commit containing this change before step 3, or expect the refresh to stop safely (it writes nothing). Then confirm with a read-only run (no `trial`).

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
- Rust in `crates/infra-edge` generates the session and core dashboard API responses. A new Wasm instance owns each response's memory and is discarded after the bytes are copied. No user-provided pointers or shared mutable request state. The API hardcodes job denial, unknown invoice and incomplete quota. The only outbound network dependency in the Worker is the public Access signing-key endpoint.
- `ISSUER`, `AUDIENCE` and `OWNER` are inherited secret text bindings. `STORAGE` holds aggregate data as secret text. `HISTORY` is the dedicated D1 binding. `MACHINES` is the telemetry D1 binding (read only by the Worker code). `CF_READ_TOKEN` and `GH_READ_TOKEN` (added by the owner 2026-12-19) are secret bindings that no code at `2ba7cbe` reads; any future use needs review. Never copy binding values or private rows into Git, logs or builds.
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

If acceptance fails, keep the owner-only gate and revert the dedicated Worker to a verified compatible version. Restore the prior verified dashboard from fddf1f4 with its matching authentication bindings and the same HISTORY binding. The stored observation format is unchanged. Preserve D1 and all observations. A data-only correction can append a newly collected, validated observation. Repeat the live checks. Serve a fail-closed maintenance response on the same guarded hostname if necessary. Removing the exact DNS record can expose the old wildcard destination. Do not remove Access or change the wildcard as a shortcut. No rollback drill has been performed.

References include [Access token validation](https://developers.cloudflare.com/cloudflare-one/access-controls/applications/http-apps/authorization-cookie/validating-json/), [application claims](https://developers.cloudflare.com/cloudflare-one/access-controls/applications/http-apps/authorization-cookie/application-token/) and [Worker modules](https://developers.cloudflare.com/workers/wrangler/bundling/).
