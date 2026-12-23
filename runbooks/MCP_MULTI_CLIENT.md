# MCP multi-client access (Claude Code, Codex, zptah, headless)

Status 2026-12-19: **offline code + tests only; not deployed.** The live `infra-mcp-dev` Worker is unchanged: `read_enabled:false` (owner-reported), and Access managed OAuth redirects only to the ChatGPT connector. Nothing here changes Cloudflare, creates tokens or enables reads. Owner steps are marked **[chờ chủ]**.

## What the code supports (`crates/infra-finops-json/src/mcp_*.rs`)
- **Transport**: MCP Streamable HTTP, `POST /mcp`, JSON responses, stateless (no `Mcp-Session-Id`). Accepts protocol versions `2025-11-25` (latest), `2025-06-18` and `2025-03-26`. `initialize` echoes a supported version, otherwise it offers the latest.
- **Discovery** (OAuth mode): `/.well-known/oauth-protected-resource` and `/.well-known/oauth-protected-resource/mcp` (RFC 9728). `/.well-known/oauth-authorization-server` (RFC 8414) is served only when a same-origin AS is configured. It advertises S256 only, public clients only and the `infra:read` scope only.
- **OAuth 2.1 policy** (`mcp_clients.rs`): PKCE S256 required (no `plain`). The RFC 8707 `resource` parameter must equal the MCP URL. Clients come from a configured list. Dynamic Client Registration exists but is **off by default** and accepts only public clients.
- **Redirect URIs**: either loopback `http://127.0.0.1[:port]/path`, `http://localhost[:port]/path` or `http://[::1][:port]/path` (any port, per RFC 8252), or an exact HTTPS allowlist entry. One fixed-host path prefix ending in `/*` is also allowed, which keeps `https://chatgpt.com/connector/oauth/*`. Host wildcards, `https://host/*`, query strings, fragments, userinfo, percent-encoding and dot segments are rejected. An invalid client or redirect URI never causes a redirect.
- **Headless** (Access mode): the agent sends `CF-Access-Client-Id` and `CF-Access-Client-Secret` to Cloudflare Access. Access checks the secret at the edge and forwards a signed `Cf-Access-Jwt-Assertion`. The Worker verifies RS256 against the team JWKS and requires the configured issuer, `type=app`, no `email` field, and an exact allowlisted `common_name` (Client ID). An empty allowlist disables this path. The Worker never reads the secret header.
  - **Service assertion:** `aud` must equal the configured 64-hex Access audience, either as a string or in a one-element array. The signed `sub` may be an empty string. `nbf` may be absent; if present it must be a nonnegative integer Unix timestamp no later than now (even explicit `null` is invalid).
  - **Interactive Access session:** `aud` must still be a one-element array; `nbf` is required. The owner email and nonempty subject are still required. OAuth keeps its separate bearer-token rules. All three paths require `iat <= now < exp` and a lifetime of at most 900 seconds.
- **Unchanged guarantees**: the baseline tools remain `get_system_status` and `docker_discovery_summary` (discovery stays double-gated); the optional `get_machine_capacity` read has its own gate below. There is no write or exec tool. `enabled` (`read_enabled`) is false unless configured. Assertions live at most 15 minutes (`exp - iat <= 900`).
- **Per-client rate limit**: `FixedWindow`, keyed by the verified client id, with optional per-client overrides. It returns 429 with `retry-after`. Its state is bounded: when the table is full it denies new clients rather than evicting active ones. Unauthenticated requests do not consume any client's budget.
- **Audit**: every response carries `Response.audit` with `client_id`, `client_kind` (`oauth` | `access_user` | `access_service` | `unauthenticated`), route, RPC method, tool, status and outcome. It holds no tokens, headers or bodies.

Client id in the audit log: for OAuth it is the `client_id` claim. For a service token it is `common_name`. For an interactive Access session it is the signed `client_id` claim if Access provides one, otherwise `access-user`.

## infra-mcp-dev Worker source (`apps/mcp`, `crates/infra-mcp-edge`)
- `apps/mcp/entry.ts` is the Worker release entry, and `apps/mcp/worker.ts` is the adapter. The adapter fetches the Access JWKS from `<ISSUER>/cdn-cgi/access/certs` (5 s timeout, no redirects, 64 KiB cap, cached 5 minutes). It verifies the RS256 signature of `Cf-Access-Jwt-Assertion` with Web Crypto, then calls the Rust Wasm core (`infra-mcp-edge` → `mcp_protocol::handle_with`). It drops `cf-access-client-secret` and `cookie` before calling Rust. It writes one `mcp_audit` JSON line per request to the console.
- Mode is Access, profile is baseline (Docker discovery hard-disabled). The per-client limiter lives in the isolate.
- Env vars (none of them are secrets): `ISSUER`, `AUDIENCE` (Access app AUD), `OWNER`, `RESOURCE` (`https://<host>/mcp`), `READ_ENABLED` (only the exact string `true` opens reads; default closed), `SERVICE_TOKENS` (comma-separated service-token Client IDs), `RATE_LIMIT_PER_MINUTE` (default 60, max 600), `RATE_LIMIT_OVERRIDES` (`<client>=<n>,…`).
- Build: `cargo build --release -p infra-mcp-edge --lib --target wasm32-unknown-unknown && node apps/mcp/bundle.ts` produces `target/mcp/worker.js` and `mcp.wasm`. Test: `node apps/mcp/test.ts`. Both run in CI through `scripts/validate_edge.sh`.
- **[chờ chủ] Deploy**: not done. Replacing the live `infra-mcp-dev` (currently the historical JS build) needs your review: target, commit, env values, rollback version, cost (Workers Free).

## Connecting clients (after the owner steps and a separately reviewed deploy)
Replace `<MCP_URL>` with the deployed resource URL (for example `https://<host>/mcp`).

**Claude Code / Claude Desktop** (OAuth via Access managed OAuth, loopback redirect):
```sh
claude mcp add --transport http infra <MCP_URL>
# then inside Claude Code: /mcp -> infra -> Authenticate (browser OTP login)
```
For Claude Desktop, add a remote MCP connector with URL `<MCP_URL>` in Settings → Connectors.

**Codex** (`~/.codex/config.toml`):
```toml
[mcp_servers.infra]
url = "<MCP_URL>"
```
Then run `codex mcp login infra`. Older Codex builds may need `experimental_use_rmcp_client = true`; check with your version (unverified here).

**zptah agents**: zptah runs Claude Code / Codex sessions, so use the same per-agent config as above. For unattended zptah agents, use the headless setup below. zptah-specific configuration was not verified.

**Headless agent** (service token; keep the secret only in the agent's secret store or environment, never in git or logs). Claude Code `.mcp.json` with environment expansion:
```json
{"mcpServers":{"infra":{"type":"http","url":"<MCP_URL>",
  "headers":{"CF-Access-Client-Id":"${CF_ACCESS_CLIENT_ID}","CF-Access-Client-Secret":"${CF_ACCESS_CLIENT_SECRET}"}}}}
```
Codex: `env_http_headers = { "CF-Access-Client-Id" = "CF_ACCESS_CLIENT_ID", "CF-Access-Client-Secret" = "CF_ACCESS_CLIENT_SECRET" }` under `[mcp_servers.infra]`.

## Owner steps in Cloudflare Access — [chờ chủ], not done by the agent
1. **[chờ chủ] Loopback redirects for CLI agents**: in Zero Trust → Access → Applications → the MCP app (`a9220b27-…`) → Managed OAuth, allow loopback/localhost redirects (currently `localhost_allowed:false`, `loopback_allowed:false`). Keep both ChatGPT entries and add no other wildcards. If Access offers Dynamic Client Registration, enable it only together with loopback/allowlist redirects. Exact UI field names are unverified.
2. **[chờ chủ] Service token per headless agent**: Access → Service credentials → Service Tokens → Create (one per agent, for example `infra-mcp-headless-<agent>`, with the shortest practical duration). Store the secret directly in that agent's secret store; do not paste it into chat, git or logs.
3. **[chờ chủ] Policy**: on the MCP app, add a policy with action **Service Auth**, include → Service Token → the token from step 2. Keep the existing owner-only Allow policy.
4. **[chờ chủ] Lifetime check**: the Worker rejects assertions that live longer than 15 minutes. Confirm the app session duration produces service-token assertions with `exp - iat <= 900`, or decide explicitly to change that bound in code.
5. **[chờ chủ] Worker config at deploy time** (separate review): the service-token allowlist is the list of **Client IDs** only (not secret), for example `INFRA_MCP_SERVICE_TOKENS=<id>.access`. Choose rate-limit values (suggested: 60/min per client, 20/min per service token). `read_enabled` stays false until you decide otherwise.
6. **Revoke**: delete or rotate the service token in Access, and remove its Client ID from the allowlist.

## Validation
`cargo test --locked -p infra-finops-json mcp_` covers valid and invalid redirect URIs, PKCE, signed service assertions (including exact string audience with no `nbf`, invalid audience, invalid or future `nbf`, non-allowlisted client, wrong issuer, email plus common name, excessive lifetime and expiration), interactive-session shape controls, rate limiting, audit, protocol versions and metadata. `scripts/gen_mcp_service_tokens.sh` regenerates the synthetic service-token fixture with a throwaway key that it deletes.

## Machine capacity (INFRA-40, source only; off by default)

`get_machine_capacity` takes no arguments. `infra.machine_capacity` v1 returns
the latest observations at one UTC cutoff and the existing M6 machine-evidence v1
projection per canonical machine (Mac, ThinkPad, VPS). A valid age of 0–420 s
is fresh; stale observations retain their values. Future, absent or malformed
observations do not become zero. See the [synthetic example](../fixtures/placement/machine-capacity-v1.example.json).
A fast view of available RAM is not allocatable RAM. For a 4 GB / 30 min job the
caller can compare the evidence, but cannot infer 30 minutes of headroom,
a price of $0, a quota, a recommendation or permission to run.

- **[chờ chủ]** Before any rollout, review the two fixed SELECTs and intended
  budget. A successful uncached call uses one read batch: 0–3 latest status
  rows and exactly 3 aggregate result rows. Those are **returned**, not billed
  rows. At the nominal cadence the window contains 864 historical samples
  (3 × 288); SQLite may read more rows/index entries for the scan, join and
  future checks. Owner's local Miniflare D1 fixture measured **7,796 rows
  read/call**: 6 for latest + 7,790 for the window, unchanged across 1–90
  days retained. One uncached poll every 5 minutes would read about 2.25M
  rows/day (288 × 7,796), about 45% of a 5M-row daily Free allowance before
  other clients. Not a production measurement or a cost guarantee. Before
  enabling, budget aggregate polling across all clients and keep
  `RATE_LIMIT_OVERRIDES` low per capacity client. A per-minute limit alone is
  not a daily budget. Check actual `meta.rows_read` only in an approved trial.
- **[chờ chủ]** Consider a 30 s per-isolate cache of the sanitized projection
  *after* admission, keyed by data source/scope, retaining its original cutoff
  (never label a cached sample newly fresh). Not implemented. No free-tier
  guarantee. Client wait is bounded to 2 s; D1 might finish after timeout.
- **[chờ chủ]** Only in a separate deployment/config review: supply the optional
  `MACHINES` binding and set **both** `READ_ENABLED=true` and
  `CAPACITY_READ_ENABLED=true`. Verified owner only by default; service
  clients need their signed ID in **both** `SERVICE_TOKENS` and
  `CAPACITY_CLIENTS`. An empty capacity list grants no service access. An
  authorized read without a working binding returns only `capacity_unavailable`.
  No Access, bindings, clients, deployment or cache changed here.

Offline: `cargo test --locked -p infra-finops-json placement::capacity`;
build the release Wasm as above, then set `INFRA_EDGE_QA_RUNNER` to the
absolute path of the prepared locked QA runner and run `node apps/mcp/test.ts`
(all signed-request and capacity tests) or `node --test apps/mcp/capacity.test.ts`
(SQLite + local Miniflare D1). The bound cutoff is explicitly an integer:
D1 binds JS numbers as REAL, which otherwise turns 5-minute slot IDs into
fractions. The latest SELECT has no cutoff parameter. No remote D1 required.
