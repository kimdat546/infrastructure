# M5 release artifact review: offline fixture only

This slice checks that the measured candidate and rollback module digests match
an independently pinned review manifest. It does not prepare a runnable bundle,
verify provider provenance, certify health or change a release. Deployment
automation remains disabled.

- Each expected fixture manifest pins a synthetic target, an immutable source
  revision, a fixture-local version label, and a SHA-256 digest for each of
  three roles: Worker, assets and API Wasm. The role set mirrors this
  repository's review shape for a Worker bundle; other release types may need
  different evidence. No paths or actual deployed file names are accepted.
- Both observed manifests must match their own pins exactly, with all three
  roles once, no unknown/extra module and no missing or changed digest.
  Reordering a complete role set is harmless. Candidate and rollback must
  refer to the same synthetic target but distinct sources and version labels
  in this exercise. The fixture's numeric labels are **not** actual platform
  version IDs; distinct source revisions are a fixture rule, not a universal
  rollback requirement. A real rollback must use its independently verified
  platform version and scope, not substitute a Git SHA.
- The command hashes fixed inert byte strings with SHA-256 and compares those
  measurements to static pins. This checks consistency only: a matching hash
  does not establish who produced an artifact, where it is active, or that
  restoring it would be authorized or healthy. The bytes are not runnable
  modules. No paths, input files, credentials, configuration, endpoints,
  provider IDs, hashes or raw bytes are emitted or accepted from the operator.

## Reproduce offline

On the prepared toolchain and locked offline dependency cache:

```sh
cargo test --locked --offline -p infra-core release_evidence
cargo test --locked --offline -p infra-finops-json --test release_evidence_cli
cargo run --locked --offline -q -p infra-finops-json --bin infra -- releases review --fixture
cargo fmt --all -- --check
```

The report says `execution: "disabled"` and contains only synthetic case
names and categorical results. The matching pair is `matches_fixture`;
changed bytes on either side, duplicate roles, a wrong rollback target or
missing rollback evidence are `blocked`. Exit 0 means the report printed,
not that a release was verified on a provider.

## Compare post-check and reversion evidence (offline fixture)

The separate `releases postcheck --fixture` command uses the same artifact
pins. Independently labelled candidate and reversion receipts must each
match their expected observer, target, source revision, version label and
module digests. The first observation must be in the candidate window and
strictly before the reversion window. Both receipts must be at most 300
seconds old at the injected review time, not in the future, and within
the fixture plan expiry. These are synthetic evidence rules, not timers
or claims about a provider's rollout behavior.

Evidence states are explicit for health, an authorized owner read,
non-owner denial **without protected data**, and private no-store behavior.
A denied owner read fails. Missing or inconclusive non-owner evidence is
unconfirmed; it is not proof that the request was denied. A matching
candidate may have no reversion observation. For reversion to match, it
must show the separately pinned known-good version and supersede the exact
candidate version that has independently validated identity and time,
even if that candidate's checks failed. An invalid or missing predecessor
withholds the reversion claim; it does not describe the real service state.
A matching reversion cannot erase the candidate's own failure.

```sh
cargo test --locked --offline -p infra-core release_postcheck
cargo test --locked --offline -p infra-finops-json --test release_postcheck_cli
cargo run --locked --offline -q -p infra-finops-json --bin infra -- releases postcheck --fixture
cargo fmt --all -- --check
```

Both phases report only synthetic categorical statuses and reasons, with
`execution: "disabled"`. No raw identifiers, digests, timestamps or
payloads are emitted. `matches_fixture` establishes neither provider
provenance nor actual health, privacy, rollback, authority or readiness.
No rollback invocation or reversion action is modeled.

## Accepted offline evidence

At PR #3 [`75b4219`](https://github.com/kimdat546/infrastructure/commit/75b4219c27bf473634d68b01cbbf0b15427f9ddc), the owner reports a clean apply and Mac PASS:
infra-core 67/67, infra-finops-json 58/58 (including
`release_postcheck_cli`), `releases postcheck --fixture`, inventory
validation and Rust formatting. This reflects only the synthetic contract,
not real staging, recovery, health, provider identity or production.

## Remaining acceptance (not authorization)

1. **Approve an isolated staging candidate.** Name the exact immutable
   source revision, artifact hashes and module roles, account/environment,
   allowed operator/observer and access, and observation window. If the
   platform assigns the version ID during approved staging preparation,
   verify and pin the actual ID before accepting any post-check evidence.
   Do not infer it from source or from a fixture label. Review provenance,
   staleness, isolation from production
   and the trial, redaction/retention, and expected zero incremental cash
   cost. Any new account, credential, access, resource or expense requires
   separate approval. Stop if the cost or evidence is unknown.
2. **Accept real post-check evidence.** On the separately approved staging
   target, independently match the active platform version, source and
   modules to the candidate pins. Confirm real health and authenticated
   owner read, non-owner denial without protected bytes, and private
   no-store behavior. Keep scoped proof with the authorized reviewer;
   publish or commit only sanitized status. Candidate, scope and observation
   window must be verifiable without exposing private URLs, IDs or raw data.
   Fixture labels, cached results and an unauthenticated redirect alone do
   not prove these checks.
3. **Approve and prove staging recovery separately.** Identify the verified
   compatible known-good platform version, immutable artifact pins and
   exact target in advance. For a stateful change, verify backup and scoped
   restoration evidence. Within a separately approved recovery exercise,
   prove that the restored version with correct artifacts superseded the
   exact candidate, then repeat the health, access, denial and no-store
   checks. A successful recovery does not reclassify a failed candidate
   as accepted. If restoration or evidence is uncertain, stop and report
   rather than retrying, changing unrelated resources or widening scope.
4. **Approve production and its recovery scope separately.** Only after
   staging and recovery are accepted, review the immutable candidate,
   exact production target and artifacts, budget, real post-checks,
   explicit stop/rollback criteria and recovery authority. No automatic
   release, retry or rollback follows from a passing fixture or rehearsal.

M5 still requires isolated staging; it does not inherit the M2 direct
release exception. This does not change M2/M3/M4 gates, the ops branch or
the seven-day trial. No deploy, rollback, provider call or live enablement
was performed for this checkpoint.
