# M6 placement evidence: offline fixture only

The [M6 checklist](../ROADMAP.md#m6-acceptance-checklist) begins with evidence
review for **one already specified synthetic proposal and target**. The
evaluator never chooses, ranks, provisions, moves or schedules any workload.
It does not ingest measurements from the M4 CLI or use Docker/MCP credits,
rates, policy exceptions or account data.

Each evidence item has its own observed time and must match both the fixed
proposal and target. At the injected fixture review time, items must be at
most 300 seconds old (inclusive) and not in the future. Four independent
checks can hold the proposal:

- **Capacity:** measured usable free memory and scratch space (MiB) must
  cover declared demand plus a separate reserve for both dimensions.
  Overflow or invalid plans hold; missing data is not zero. A fresh single
  observation is not sustained capacity, reserved headroom or proof of CPU
  throughput. No M4 CPU utilization is converted into schedulable capacity.
- **Cost and credits:** require an explicit zero incremental cash upper bound
  and either no credit use or sufficient explicitly eligible credit. The
  fixture's provided cost/credit coverage must reach the end of the full
  planned duration, inclusive. Unknown cost or eligibility, a positive
  cash bound, insufficient credit or a short coverage window holds. This
  does not verify balances, enforce a cap or extend provider validity.
- **Protected services:** require separate evidence of no planned impact
  on Dify and AdGuard. A cheap workload or surplus capacity cannot clear
  either service. Unknown or potential impact holds.
- **Recovery:** require scoped rollback-review evidence even for stateless
  work. The fixed stateful profile additionally requires backup evidence
  and a scoped restore-drill result within its independently pinned elapsed
  time and data-loss limits. Only a pre-pinned stateless profile omits those
  limits. A declaration is not real backup, restore or rollback proof.

## Reproduce offline

```sh
cargo test --locked --offline -p infra-core placement_evidence
cargo test --locked --offline -p infra-finops-json --test placement_evidence_cli
cargo run --locked --offline -q -p infra-finops-json --bin infra -- placement review --fixture
cargo fmt --all -- --check
```

The command accepts no file, environment, host, credential or provider
inputs. It prints only categorical synthetic outcomes, with
`execution: "disabled"`. The complete fixture prints
`fixture_evidence_complete`. Missing, insufficient or unresolved cases print
`hold` with per-check reasons. Exit 0 means the fixture report printed,
not that any workload can be moved. No actual identities, amounts, topology,
rates, job actions or measurements are emitted.

## Accepted offline evidence

The owner reported a clean apply and Mac PASS at [PR #3](https://github.com/kimdat546/infrastructure/pull/3) [`65fd722`](https://github.com/kimdat546/infrastructure/commit/65fd722298c9f186b7a6bbf93a389710f0e71187):
infra-core 72/72, infra-finops-json 60/60 including `placement_evidence_cli`,
`placement review --fixture`, inventory validation and Rust formatting.
This closes the scoped offline proof only. The 300-second limit and fixed
proposal describe fixtures, not an authorization or a production policy.

## Separate approval gates (not authorization)

1. **Evidence read.** Determine one exact workload/revision and target.
   Approve the existing read-only evidence path, provenance, fields,
   recipient, representative workload window and zero incremental cash
   constraint. Verify real capacity and reserves, duration, independent
   Dify/AdGuard protection, eligible credit, and cost constraints covering
   the full window (including any delayed or untracked usage). A dated
   estimate or an old credit number cannot clear the gate.
2. **Recovery review or separately authorized rehearsal.** Require scoped
   verified rollback evidence for any workload. For stateful work, review
   independently measured backup/restore provenance, target, elapsed time
   and data-loss bounds. Approve any real rehearsal before touching an
   isolated target. Do not disrupt protected services or expose private
   topology, data or credentials in evidence. Stop at Unknown/Hold on
   missing, contradictory or out-of-scope proof.
3. **One placement pilot.** Only after the previous gates pass, separately
   approve the exact workload, target, time limit, ownership, enforceable
   cost/failure bounds and recovery/cleanup scope. Verify the bounded
   terminal result and reconcile usage or reservations; no retry, automatic
   fallback, related resource mutation or expansion follows. Any access,
   Docker/MCP enablement, paid resource, transfer or deploy is separately
   approved; no existing exception automatically grants authority here.
4. **Accept and decide broader use separately.** A successful isolated
   pilot is not production rollout or periodic review approval. Require
   its own owner decision and limits; keep automation disabled otherwise.

Do not treat this runbook as a connection, placement, restore or scheduling
instruction. M2–M5 approval gates, the ops branch and the separate seven-day
trial remain unchanged.
