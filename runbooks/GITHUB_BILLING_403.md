# GitHub billing 403 investigation

Second probe 50015800381: GH_BILLING_TOKEN present, usage and summary 403. Exact cause unknown. Official endpoint reference https://docs.github.com/en/rest/billing/usage?apiVersion=2026-03-10 lists fine-grained PAT and Plan user read; usage requires enhanced billing platform; summary preview. General tutorial https://docs.github.com/en/billing/tutorials/automate-usage-reporting instead says classic PAT required. This conflict is not proof of the cause. https://docs.github.com/en/rest/using-the-rest-api/troubleshooting-the-rest-api documents permission header and rate limits. Added explicit User-Agent and sanitized fixed error categories; no raw messages/headers printed.

Check owner identity, expiry, resource owner, token type and Plan read account permission. Confirm enhanced billing eligibility if unclear. On separate approval, test GET /user locally (only compare login) and one GET billing usage; inspect X-Accepted-GitHub-Permissions and rate-limit indicators without exposing token. Never broaden PAT or auto-retry. Use dashboard exports or GitHub Support if denied. Manual quota evidence retained; API actual values unknown.

## Monthly account summary: offline acceptance

Detail and summary are separate GET responses for the same requested login,
year and month. A detail 403 can coexist with a useful summary and does not
prove the token type, quota, or invoice. For historical evidence keep its
original time, provider endpoint and source; never commit account values.

The native collector still reports v1 `status` and `reported_metered_totals`
from detail only. Its additive `verified_monthly_summary` is either null or a
narrow, owner-only projection. The summary response must confirm the personal
login (case-insensitive) and exact monthly year/month; narrowed, paginated,
empty, denied or malformed evidence is not promoted. Missing amounts are not
zero. Show gross, discount and provider-reported net separately. Only combine
quantities with the same product, SKU and unit. Do not add detail and summary,
assume a currency, assign repo costs, or infer balances, invoices or spending
authority. The timestamp is when the collector read the response, not an
invoice-finalization date. Public/demo bundles must not include private data.

Only for offline checkout validation, with the locked toolchain/cache ready:

```sh
cargo test --locked --offline -p infra-finops-json --test provider_adapters
cargo test --locked --offline -p infra-finops-json
cargo run --locked --offline -q -p infra-finops-json --bin infra -- finops github --fixture
```

`--fixture` injects a stopped detail request (403) and a wholly invented,
mixed-unit summary. It prints the narrow view only, without consulting env or
the network. Unrepresentable decimals are withheld instead of rounded to zero.
This command is not an ingestion job. Older wire fixtures still compare every
original key. `cargo fmt --all -- --check` is a separate formatting gate.

**Optional later live validation (not run or authorized by this change):**
have the owner confirm target personal login and calendar period. With fresh,
scoped read-only access, compare one authenticated summary response to the
private view for that period. Check scope, exact source, collection timestamp,
each unit group, official gross/discount/net and zero vs unknown. If denied,
stop; do not widen permissions or retry. Keep the response outside Git,
builds, CI and logs. A verified production delivery path and acceptance of the
dashboard owner/session gates are separate prerequisites. Do not change or
backfill the bounded trial.
