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

Live optimization would separately require owner-scoped genuine evidence,
a measured workload and failure bounds, authorized restore evidence, and
fresh verified cost/credit constraints. No connections, trials, periodic
reviews, activation or spending follow from this fixture.
