# M3 job evidence preview (offline only)

This milestone evaluates whether synthetic evidence for **one standard hosted
Linux build/test job** is internally consistent. It does not accept commands,
read provider state, grant authorization, enforce a spend limit or reserve
quota. There is no dispatch, cancellation, retry, shell execution, job storage,
dashboard binding or deployment. The existing execution lock is unchanged.
The [receipt fixture](GITHUB_JOB_EVIDENCE.md) reuses the synthetic reviewed
identity as an independent comparison boundary, not as permission to act.

The expected review must pin the exact owner, repository, workflow, commit
and requested timeout. The model accepts a timeout from 1 to 10 whole minutes
and requires matching included runner minutes and an independently verified
no-paid-overage control for the same owner. The cap and freshness window are
preview limits, not GitHub plan terms, actual cost evidence or an approval.
The workflow history must be complete for that owner/repository/workflow
across **all revisions**: an active, unresolved, ambiguous or unavailable prior
run blocks the review. Review, history and quota observations must have
nonzero UNIX-second timestamps, no later than the injected review time and
strictly less than 300 seconds old. The review expiry itself is exclusive. Missing, future, stale
or mismatched evidence blocks; a successful preview does not keep observations
fresh or prove durable exclusivity. A future live design must obtain and
authenticate evidence independently, and enforce a durable reservation;
this module does neither. Do not use caller assertions as proof.

Use the prepared offline Rust environment:

```sh
cargo test --locked --offline -p infra-core job_review
cargo test --locked --offline -p infra-finops-json --test job_review_cli
cargo run --locked --offline -q -p infra-finops-json --bin infra -- jobs review --fixture
cargo fmt --all -- --check
```

The command accepts no external inputs. It prints two fixed synthetic cases:
`complete_evidence` is `review_ready` and `missing_quota` is `blocked` with
`quota_missing`. The report always says `execution: "disabled"`; exit 0 means
only that the fixture report printed. The test invokes the same CLI, checks
the exact sanitized JSON, verifies the working directory stays empty and rejects
unsupported modes. For workspace
regression use `bash scripts/validate_rust_offline.sh` on an already prepared
machine. No live action, provider policy acceptance or scheduling is implied.
