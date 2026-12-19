# Unified Rust FinOps collectors

GitHub and Cloudflare fixed read-only routes now implemented in `crates/infra-finops-json`. Full legacy report schema is compared against independent frozen synthetic fixtures (24 provider cases and 4 combined cases), with transport injected. No inference of quota, actual invoice, cash paid or execution permission. The USD 0 incremental budget is policy, not verified provider enforcement.

Offline from repository root: `cargo test --workspace --locked --offline` and `bash scripts/validate_rust_offline.sh`. No real credentials. The Rust native CLI requires explicit `--live`; actual HTTPS transfer and security review remain outstanding. **Do not run live collection in a public repository or CI log.** Following separate owner approval, use scoped local environment credentials and `cargo run --locked --offline -p infra-finops-json --bin infra -- finops collect --live`. Exit 0 available; 2 partial; 1 configuration/invocation failure. Keep reports private.

Previous JavaScript implementation is preserved at immutable revision 9d3765f1f2e46e7478366d5f483afa7e1d6c2bf6; the old entrypoints are retired from the active tree, not deleted from Git history. No production cutover or provider calls in migration. The inert read template remains disabled.
