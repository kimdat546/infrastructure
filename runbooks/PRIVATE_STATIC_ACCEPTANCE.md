# Private static origin acceptance

## Local evidence, 2026-12-18 ICT

The Rust origin passed local signed integration checks. This document describes the optional native origin. The deployed [Workers release](PRIVATE_DASHBOARD.md) has a separate acceptance path. Set `INFRA_PRIVATE_ASSETS_DIR` to an operator-owned private build. Keep the artifact and ancestors immutable during startup. The server loads eight pages and allowed assets into memory once. A private-build marker and CSP meta guard against packaging errors. Neither authenticates a build. Only deploy a reviewed immutable artifact.

Limits are 4 MiB per file, 32 MiB total, 512 files, 512 entries scanned under `_app` and depth 8. The tested build contained 8 HTML pages and 24 assets, about 175 KiB total, with a largest file below 49 KiB. No symlinks, source maps or unknown file types under `_app`. Requests never select a filesystem path. Only exact GET routes without queries are served. Responses disable caching. HTML, assets and API use the same Host, Origin, key expiry and signed identity checks. The app root uses external CSS. The only style attribute hash matches Kit 3.5.3's hidden navigation announcer.

## Reproduce in an isolated checkout

Use Rust with rustfmt, Clippy and the wasm32-unknown-unknown target, Node 24, locked dependencies and a Playwright-compatible Chromium. Reserve loopback ports 4173 and 8787. Run from the repository root.

```sh
set -eu
cargo fetch --locked
bash scripts/validate_rust_offline.sh
cargo build --locked --offline -p infra-api
(cd apps/dashboard && npm ci --ignore-scripts --no-audit --no-fund)
export PATH="$PWD/apps/dashboard/node_modules/.bin:$PATH"
bash apps/dashboard/validate-gallery.sh
bash apps/dashboard/validate-preview.sh
bash apps/dashboard/prepare-demo.sh
cd apps/dashboard
unset VITE_INFRA_PRIVATE
npm run check
npm run build
npm test
export VITE_INFRA_PRIVATE=1
npm run build
playwright test --config playwright.private.config.ts
node acceptance/private-origin.ts
```

The last command generates a temporary RSA keypair in memory and writes only the public key set to a temporary directory. It spawns the real Rust binary with synthetic identity settings. HTTP probes compare all emitted assets and pages byte-for-byte and check both endpoints. They also test forged, missing, expired, duplicate and wrong identity assertions, wrong host/origin, traversal, unknown paths, query rejection and POST denial. Playwright intercepts requests before network delivery, supplies the assertion and forwards to loopback. It checks a direct FinOps link, keyboard, theme, route navigation, mobile reload, CSP errors and loss of authorization. This does not exercise public TLS, a real Access session, Tunnel or live providers. No private credentials are required.

## Only if a native origin is needed later

The following is the historical Tunnel design. Do not create a second Access app or change the active Worker domain. Re-evaluate this plan before any native cutover.

- Review existing signed-token verifier against real Cloudflare Access claims. Implement bounded TLS JWKS retrieval/rotation and fail closed on expired/unavailable keys; never derive issuer or network destination from a token. Separate trusted config from repository. Dependency/advisory/license review and threat model required.
- Verify candidate origin CPU/RAM/disk, available loopback port, cloudflared and service user; choose existing capacity, no exposed admin/SSH/Docker sockets, no additional spend. No origin host shell connector currently available.
- Once accepted, create dedicated owner-only OTP Access app for entire infra.hypercoding.dev (15m), no bypass. Validate exact hostname and distinct AUD. Create dedicated Tunnel with Protect with Access (required=true, correct teamName/AUD), origin http://127.0.0.1:8787, exact Host header, final catch-all 404. Use private secret storage, not repo, transcript or logs. Verify Access application before publishing only the exact hostname; leave apex/wildcard/other apps untouched.
- Run unauthenticated denial, actual owner browser OTP and signed API/static acceptance over HTTPS. Verify no direct origin reachability, no cache leakage, no mutation and no synthetic data. Record immutable revision, observed health, test results and billing unknowns. Rollback only this dedicated hostname/tunnel/service: remove its ingress/DNS after verifying target, stop dedicated origin, retain Access while any ingress exists. No existing service changes.
- Current read-only Cloudflare evidence: active zone, no exact DNS/Worker custom domain/Access app for infra, wildcard A exists, zero non-deleted tunnels, one OTP IdP. No writes. Wildcard means lack of an exact record is NOT a guarantee the hostname does not resolve. No deployment.

Sources: https://svelte.dev/docs/kit/%40sveltejs-kit-vite ; https://developers.cloudflare.com/tunnel/reference/origin-parameters/ ; https://developers.cloudflare.com/cloudflare-one/access-controls/applications/http-apps/self-hosted-public-app/.
