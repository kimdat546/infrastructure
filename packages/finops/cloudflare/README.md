# Cloudflare billing collector (Rust)

Four fixed read-only GET routes: subscriptions, usage, history (first page), credits. Native CLI `cargo run --locked --offline -p infra-finops-json --bin infra -- finops cloudflare --live` only after separate approval using scoped CLOUDFLARE_ACCOUNT_ID and CLOUDFLARE_BILLING_TOKEN in local environment. BILLING_SINCE / BILLING_UNTIL optional UTC YYYY-MM-DD dates, end exclusive, default last seven complete days, max 31 days. Do not print or commit live reports or tokens.

Offline: `cargo test --locked --offline -p infra-finops-json`. Frozen independent reports cover zero/unknown, missing/duplicate days, nine metrics, wrappers, pagination, malformed responses, safe shape diagnostics, credit units and failures. Subscription sums are not invoices. No quota or spending authority. Legacy JS retired after offline parity; native HTTPS/security validation still pending. See [unified collector](../README.md).
