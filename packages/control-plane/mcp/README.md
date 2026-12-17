# Infrastructure MCP — read-only scaffold (not deployed)

Owner confirmed custom MCP server option is visible in ChatGPT on 2026-12-17. This confirms configuration UI only, not actual read/write tool entitlement or successful connection. Use new stateless Agents SDK MCP handler (SDK v2, `agents/mcp/server`, `@modelcontextprotocol/server`). No npm dependency installation, lockfile or bundled Worker yet. No publicly callable endpoint or default Worker export.

The tool adapter reuses the existing JS discovery reference temporarily to unblock Rust builds. Only get_system_status and docker_discovery_summary are registered; neither can create, execute, stop or delete. Owner identity and infra:read scope must be derived from authenticated OAuth context. Discovery defaults disabled, requires explicit server-side flag and secrets; only sanitized counts and HTTP outcomes are returned. No balance or account identity inferred from list. Never set auth context from user payload or unverified headers.

Before deploy: verify current Workers plan/quota and account; use Cloudflare's supported OAuth integration with an owner-only identity allowlist, exact audience and scopes, PKCE, token expiry/revocation, and verified auth context mapping. Choose isolated worker infra-mcp-dev, no existing DNS/routes/resources modified. Use official Cloudflare cf CLI guidance for new projects. Pin compatible SDKs and lock dependencies, bundle and test the actual Worker with MCP Inspector, including unauthorized and wrong-owner rejection and real OAuth handshake. Do not expose a public unauthenticated endpoint, even temporarily. Only after auth test, owner adds DOCKER_SANDBOX_USERNAME and DOCKER_SANDBOX_PAT in Worker Secrets (not chat). Enable read-only discovery only after account and billing scope verified. Connect actual HTTPS /mcp endpoint in ChatGPT with OAuth. Write tools require separate implementation, durable account credit reservation, exclusive lock, verified provider schemas/TTL, receipt-bound cleanup and full approval gates. No general shell, production access, or arbitrary URL. Existing Rust core remains source of future policy.

References:
- https://developers.cloudflare.com/agents/model-context-protocol/apis/handler-api/
- https://developers.cloudflare.com/agents/model-context-protocol/guides/remote-mcp-server/
- https://help.openai.com/en/articles/12584461-connecting-custom-mcp-servers-in-chatgpt

Mock tool-policy functions were exercised with nine passing assertions in the current JS tool runtime. Node test file authored for repeatable execution; SDK integration not compiled or tested. No actual Docker requests, Cloudflare writes, deployments, workflows or credit use.
