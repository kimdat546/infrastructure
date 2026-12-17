# Unified FinOps collectors

Phase 2: GitHub + Cloudflare read-only adapters, first live probe partially verified (Cloudflare authenticated; GitHub token missing). Report has separate provider statuses, timestamps, windows and raw-normalized evidence. A provider failure does not erase the other. Never sum non-comparable amounts or infer spend authorization. Overall available means provider probes returned usable data, not that quota or billing baseline is complete. The USD 0 incremental budget is a policy, not an enforced provider limit.

Run offline from repository root with Node 22+:

```sh
node --test packages/finops/cloudflare/collector.test.mjs packages/finops/github/collector.test.mjs packages/finops/collector.test.mjs
cargo run --locked --offline -p infra-finops-json --bin infra -- inventory validate
```

New tests: 16 GitHub mock assertions, 6 combined mock assertions executed in authoring JS runtime; existing Cloudflare suite unchanged (14 previously passed there). Native Node suite and Python validator passed in first live probe for the earlier revision. Current revision requires revalidation. Combined tests inject mock provider collectors.

Next live test (requires separate approval): set GITHUB_BILLING_USERNAME, GH_BILLING_TOKEN, CLOUDFLARE_ACCOUNT_ID and CLOUDFLARE_BILLING_TOKEN securely in local environment, optional periods per provider docs. Then `node packages/finops/cli.mjs --live`. Output JSON to stdout, exit 2 on partial, 1 on invalid invocation. Output contains private billing metadata; keep local or review before sharing. Do not commit reports with sensitive data. No report upload/auto-commit.

GitHub calendar month default vs Cloudflare last seven complete UTC days default; no cross-provider total. Actual budget settings, invoice and remaining quota stay null. Do not activate new potentially billable workloads. Existing standalone Cloudflare workflow remains inert; unified alternative in templates/workflows/finops-read.yml.disabled is not runnable until reviewed/pinned and explicitly approved.
