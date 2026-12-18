# Private dashboard on Cloudflare Workers

## Release of 2026-12-18 ICT

[infra.hypercoding.dev](https://infra.hypercoding.dev) serves the private SvelteKit build and same-origin Rust WebAssembly API from one Worker. The previous [loopback origin](PRIVATE_STATIC_ACCEPTANCE.md) remains an independent local option. No VPS or Tunnel is needed to serve the dashboard. Private machines remain disconnected. No scheduled jobs, provider API tokens or paid services were added.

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
- `ISSUER`, `AUDIENCE`, `OWNER` and `INVENTORY` are secret text bindings. Never copy their values into Git, logs, builds or chat. The inventory binding is an array of observed Unix seconds and seven counts in this order — Worker scripts, Pages projects, D1 databases, R2 buckets, DNS zones, Access apps, non-deleted Tunnels. Missing counts use -1 and appear as unknown. Rust marks the snapshot stale after 24 hours. The first sample was collected before uploading the Worker, so the sample excludes this new script.
- Refresh in the UI reloads that saved sample. It does not poll provider APIs. For the next update use authenticated read-only Cloudflare list operations, validate pagination and extract only aggregate counts. Replace the snapshot only with verified evidence, keep the other three bindings unchanged and verify the resulting version. Do not create a background schedule or grant the Worker administrative credentials.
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

Live unauthenticated checks returned HTTP 302 to the expected Access login for all eight routes, both API paths, one JS module and one CSS file. The login page returned 200 and showed an email form. Owner OTP and authenticated HTTPS acceptance remain pending. Check Overview for a dated snapshot and FinOps for unknown invoice. A genuine session is required. Never ask for a code, assertion or cookie. Verify session loss, denial for other accounts and absence of cross-user cache leakage before broadening functionality.

If acceptance fails, keep the owner-only gate and revert the dedicated Worker to a verified compatible version. For this initial release there is no earlier known good version. Serve a fail-closed maintenance response on the same guarded hostname if necessary. Removing the exact DNS record can expose the old wildcard destination. Do not remove Access or change the wildcard as a shortcut. No rollback drill has been performed.

References include [Access token validation](https://developers.cloudflare.com/cloudflare-one/access-controls/applications/http-apps/authorization-cookie/validating-json/), [application claims](https://developers.cloudflare.com/cloudflare-one/access-controls/applications/http-apps/authorization-cookie/application-token/) and [Worker modules](https://developers.cloudflare.com/workers/wrangler/bundling/).
