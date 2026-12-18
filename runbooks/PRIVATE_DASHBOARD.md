# Private dashboard on Cloudflare Workers

## Release of 2026-12-18 ICT

[infra.hypercoding.dev](https://infra.hypercoding.dev) serves the private SvelteKit build and same-origin Rust WebAssembly API from one Worker. The previous [loopback origin](PRIVATE_STATIC_ACCEPTANCE.md) remains an independent local option. No VPS or Tunnel is needed to serve the dashboard. Private machines remain disconnected. No scheduled jobs, provider API tokens or paid services were added.

## Current deployment

The owner confirmed sign-in on the first release. [fa47647](https://github.com/kimdat546/infrastructure/commit/fa47647a322bb4b5cd68d2160e6e82899bdd64b8) introduced the v3 provider snapshot. [54b881c](https://github.com/kimdat546/infrastructure/commit/54b881c75b343520ae4550b752d3fef433ec8bd6) adds Workers analytics to Compute and FinOps. The following SHA-256 values matched the raw modules downloaded from the active deployment.

| Module | SHA-256 |
|---|---|
| api.wasm | `e3dbdc4a0f8fd636fadccb5bffe4d866deac6d837222ed76ccbac44c70e08368` |
| assets.js | `56f3f244f1dba2bfc97c178c8aed41f584b8d7c63e0c9d788eff8e43e40aa16f` |
| worker.js | `1c5db8ec7b7cc640b6abc5168fd51ca7349a27ee15019dba9bbb7a207138f8dc` |

### Refresh the private snapshot

Refresh in the browser reads the stored observation. A collector runs separately with authenticated read-only connections. Keep all response bodies, identities, private counts and tokens outside Git, build artifacts and logs. Record the start time in Unix seconds. Check account selection and complete pagination before combining results. Reject duplicate IDs, partial pages, contradictory totals or mixed accounts.

Prepare one flat JSON array in this order. Positions start at zero.

| Positions | Contents |
|---|---|
| 0 | Collection start time |
| 1–7 | Cloudflare scripts, Pages projects, D1 databases, R2 buckets, visible zones, Access apps and non-deleted Tunnels |
| 8–10 | Owned GitHub repos visible to the connection, public, private and archived. Archived overlaps the first two groups. |
| 11–14 | Vercel projects, latest production attempt READY, ERROR and no production attempt. Query once per project with target production and limit 1. Remaining statuses count as other. A failed attempt alone does not establish downtime. |
| 15 | Cloudflare subscriptions |
| 16–18 | Cloudflare usage, Cloudflare credits and Vercel current-month cost API outcomes. Use 1 for readable, 0 for the two Cloudflare denials or Vercel costs_not_found respectively, and -1 for unknown. No monetary values. |
| 19–24 | Account requests, errors, subrequests, then the same three for the dashboard Worker |

Run [traffic.graphql](../apps/edge/traffic.graphql) for the verified account from midnight UTC inclusive through the start of the current minute exclusive, using position 0 as the clock. Require one account and one aggregate row per group. These adaptive estimates have no billing authority. If unavailable, omit all six traffic fields and use the 19-value format. Never fill missing traffic with zeros.

From the repository root, build the reviewed release and pipe the private JSON through stdin into `node apps/edge/check-inventory.ts`. It exercises the built Wasm and TypeScript decoder. Replace a sample only after success within ten minutes of collection. On failure keep the previous release. Stage a Worker version with the same reviewed modules, strict inheritance of the three authentication bindings and a replacement secret-text INVENTORY. Inspect version, module digests, runtime, binding types and policy before activation. Confirm the active version and repeat the denial and digest checks below. Do not grant provider credentials to the Worker or enable a schedule.

The dashboard requests `application/vnd.infra.inventory.v4+json` on the same-origin dashboard API. An explicit v3 request gets provider data without traffic. The default response stays at v2 for older clients. The Worker can also serve the older 8-value Cloudflare format. Never refresh the timestamp on old evidence.

## Original deployment

Source [b7d4327](https://github.com/kimdat546/infrastructure/commit/b7d432744babed1b8df446f616cefdb31fea3b71) was built and tested locally. The original deployment was downloaded from the Cloudflare API and each raw multipart section matched these SHA-256 values.

| Module | SHA-256 |
|---|---|
| api.wasm | `5d9b38880c1edf41c20dc1c8877a328895e030ff7c9392a824b5af6042078b72` |
| assets.js | `a323a5f72b436fb9219c08889cfaf0089f40bbabd7e253e75492d19da503108c` |
| worker.js | `9be455905f1717574abfc0209ba347784961e7db7fbbdf1a1160da29355429ee` |

A rebuild may produce different SvelteKit version strings. Verify a deployment against its own reviewed output. Preserve binary bytes when parsing a download. Treating a Wasm multipart field as text corrupts the comparison.

## Trust boundaries

- A dedicated self-hosted Access application covers only the exact hostname, including the API and all assets. One allow policy uses the same single owner email as the existing Infrastructure policy. OTP is the only allowed IdP. Application sessions last 15 minutes. The HttpOnly attribute is enabled. No bypass, wildcard, public preview or workers.dev URL is enabled for this service.
- The TypeScript Worker checks HTTPS origin, Host, optional Origin, a single signed application assertion, issuer, audience, owner, type, subject and timestamps. Web Crypto verifies RS256. Only the fixed team issuer supplies public keys. Fetches reject redirects, time out at 5 seconds, cap the body at 64 KiB and expire cached keys after 5 minutes. Unknown key IDs are denied until refresh. No JWT, cookie, identity or provider response is logged by the application. Only GET without body or query is accepted. HTML, assets and API responses use no-store.
- Rust in `crates/infra-edge` generates both API responses. A new Wasm instance owns each response's memory and is discarded after the bytes are copied. No user-provided pointers or shared mutable request state. The API hardcodes job denial, unknown invoice and incomplete quota. The only outbound network dependency in the Worker is the public Access signing-key endpoint.
- `ISSUER`, `AUDIENCE`, `OWNER` and `INVENTORY` are secret text bindings. Never copy their values into Git, logs, builds or chat. The private inventory format is documented above. Rust marks the snapshot stale at 24 hours.
- `infra-api` on Linux is separate. Default mode takes an expiring trusted public JWKS file. Explicit `INFRA_ACCESS_JWKS_MODE=https` excludes file settings, uses a fixed HTTPS GET via system curl and refreshes every 300 seconds, retrying after 60 seconds on failure. No failed refresh extends the 900-second expiry. This native process is not part of the Worker deployment.

## Reproduce locally

Use Node 24, Rust stable with rustfmt, Clippy and the wasm32-unknown-unknown target. Fetch the Cargo lock and install the locked dashboard packages with lifecycle scripts disabled. Provide a compatible Playwright Chromium and isolated Miniflare 4.20260730.0 via NODE_PATH. The recorded run used Rust 1.100.1, Node 24.24.0, Chromium 158 and workerd 1.20260730.1. No Miniflare or browser binary is shipped to the Worker.

```sh
set -eu
export PATH="$PWD/apps/dashboard/node_modules/.bin:$PATH"
bash scripts/validate_rust_offline.sh
bash apps/dashboard/validate-gallery.sh
bash apps/dashboard/validate-preview.sh
cargo build --locked --offline -p infra-api
bash apps/dashboard/prepare-demo.sh
(cd apps/dashboard && unset VITE_INFRA_PRIVATE && npm run build && npm test)
bash scripts/validate_edge.sh
```

The Worker test restores the incoming hostname in a test-only Miniflare wrapper because its local transport substitutes the loopback socket address. The release contains only the three modules above. The wrapper, keys and fake inventory never ship. Tests inject short-lived signed fixtures and simulate the public JWKS endpoint, including redirects, oversized input and duplicate keys.

## Deployment, acceptance and recovery

The dedicated Worker is `infra-dashboard`. Use only the verified account and exact hostname. Before modifying a release, re-read the current Access policy, OTP IdP, Worker version, secret binding names, route and DNS. Stop on drift or an unrelated target. Keep the existing apex, wildcard and other apps untouched. Preserve the last known good version and binding configuration. Upload only the reviewed modules with ES module entrypoint worker.js and compatibility date 2026-07-30. Never publish the demo. Disable workers.dev, previews and alternate routes. Verify the Access policy before routing traffic. Keep Access in place throughout recovery.

Live unauthenticated checks returned HTTP 302 to the expected Access login for all eight routes, both API paths, one JS module and one CSS file. The login page returned 200 and showed an email form. The owner confirmed the initial login. Authenticated production checks after the updates remain separate from the signed local tests. Check Overview for a dated snapshot and FinOps for unknown invoice. A genuine session is required. Never ask for a code, assertion or cookie. Verify session loss, denial for other accounts and absence of cross-user cache leakage before broadening functionality.

If acceptance fails, keep the owner-only gate and revert the dedicated Worker to a verified compatible version. For a v4 rollback, restore the previous verified v3 version with its matching 19-value sample and unchanged authentication bindings. The older code cannot read a v4 sample. Repeat the live checks. Serve a fail-closed maintenance response on the same guarded hostname if necessary. Removing the exact DNS record can expose the old wildcard destination. Do not remove Access or change the wildcard as a shortcut. No rollback drill has been performed.

References include [Access token validation](https://developers.cloudflare.com/cloudflare-one/access-controls/applications/http-apps/authorization-cookie/validating-json/), [application claims](https://developers.cloudflare.com/cloudflare-one/access-controls/applications/http-apps/authorization-cookie/application-token/) and [Worker modules](https://developers.cloudflare.com/workers/wrangler/bundling/).
