# Rust FinOps JSON boundary and CLI

Separate from dependency-free infra-core; serde_json 1.0.157 pinned and Cargo.lock retained. Bounded response parsing, strict typed projections, full legacy GitHub/Cloudflare report schema, row/group aggregates, sanitized diagnostics, fixed provider routes and native Unix curl transport. Recognized previous-only Link does not mark next page; malformed/unknown links conservatively mark incomplete. Unknowns stay null; no authorization or invoice inference.

CLI supports offline demo and inventory validation; explicit `finops github|cloudflare|collect --live` only after separate owner approval, with scoped environment credentials and private report output. Native transport requires trusted patched /usr/bin/curl with header_json support. No live HTTPS transfer tested. Mock tests cover complete wire report, route construction, redaction, independent provider failures and credential isolation.

[CI 50138967428](https://github.com/kimdat546/infrastructure/actions/runs/50138967428) validated 54 Rust tests including 28 full independent report cases, native/Wasm, fmt and Clippy after legacy source retirement. Full dependency/license/security and live TLS/deadline/streaming acceptance remain; no deployment or real credential use.

Native MCP resource-server verifier and stateless request boundary: `mcp_auth`, `mcp_protocol` and `mcp_policy`, with 32 signed, 74 protocol and 17 policy independent cases. `ring=0.17.14`, `base64=0.22.1` native-only, Cargo.lock retained. No HTTP listener or live OAuth/JWKS/platform integration, no production deployment. Native verification modules intentionally excluded from wasm32 target; do not claim Worker compilation. Full security and dependency review remains pending.
