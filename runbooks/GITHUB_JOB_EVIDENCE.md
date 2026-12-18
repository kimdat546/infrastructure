# M3 GitHub job receipts (offline fixture only)

The [bounded review preview](M3_JOB_REVIEW.md) and this receipt report share a
fixed synthetic reviewed candidate. The receipt classifier takes the reviewed
owner, repository, workflow and immutable commit from that review, plus an
independent expected run, attempt and required-job set. The normalized
observations in the fixture are separate inputs. None are authenticated
provider observations. A `review_ready` result is informational, not
authorization, and a receipt does not reserve or release quota.

The model only classifies a bounded, complete required set. Missing, partial,
out-of-window or unrecognized evidence remains Unknown. An explicitly empty
set is not success. Queued/running evidence for the full expected set is
pending. Terminal success requires matching successful terminal evidence from
**every** reviewed job; a different known terminal outcome needs corroboration
from a terminal job. A conflicting scope, unexpected/duplicate job or
contradictory phase/conclusion is rejected. These are conservative rules over
normalized fixture data, not a claim about every GitHub provider status. The
window is the reviewed start through the explicit evaluation time (inclusive);
it is not an automatic freshness guarantee or provider attestation.

```sh
cargo test --locked --offline -p infra-core github_receipts
cargo test --locked --offline -p infra-finops-json --test job_review_cli
cargo run --locked --offline -q -p infra-finops-json --bin infra -- jobs receipts --fixture
cargo fmt --all -- --check
```

The exact fixture command prints only synthetic status and detail codes:
Unknown (no observation and partial), Empty, Pending, terminal success and
failure, and Rejected (wrong attempt, wrong commit and false success).
`execution` is always `"disabled"`. Exit 0 means the report printed, not that
any job ran or succeeded. The existing `jobs review --fixture` output is
unchanged. The CLI integration test checks expected JSON and an empty working
directory, and refuses live, extra-argument and dispatch modes.

No external input, raw logs, run/job IDs in output, credential, provider
mapper, workflow, clock access, network, persistence, UI or dispatch path is
added. These fixtures do not close M3 or enable cancellation, retry, execution,
production changes or the separate seven-day trial.
