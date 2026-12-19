# GitHub personal billing collector (Rust)

Rust native adapter and explicit CLI: `cargo run --locked --offline -p infra-finops-json --bin infra -- finops github --live` only after owner approval with securely loaded GITHUB_BILLING_USERNAME and GH_BILLING_TOKEN. Optional GITHUB_BILLING_YEAR / GITHUB_BILLING_MONTH default to current UTC month. Never paste tokens or publish reports. Fixed GET usage/summary routes, API version 2026-03-10; no redirects or retries, bounded body and timeout. Summary is supplemental. Previous-only Link does not imply a next page; malformed/unknown relations conservatively mark coverage partial.

Offline full report fixture and injected transport tests: `cargo test --locked --offline -p infra-finops-json`. Preserves reported rows, grouping, reconciled amounts, denial categories and unknowns; currency, quota, cash and invoice remain unverified.

## Synthetic monthly view (offline)
```sh
cargo test --locked --offline -p infra-finops-json --test provider_adapters
cargo run --locked --offline -q -p infra-finops-json --bin infra -- finops github --fixture
```
`--fixture` injects a stopped detail request (403) and a wholly invented, mixed-unit summary, and prints the narrow view only, without consulting env or the network. Unrepresentable decimals are withheld instead of rounded to zero. Not an ingestion job. Do not add detail and summary, assume a currency, assign repo costs, or infer balances, invoices or spending authority.

Live status: see [costs runbook](../../../runbooks/COSTS.md#billing-collectors). The former 403 investigation runbook was removed on 2026-12-19 (last revision `5975d01`). See [unified collector](../README.md).
