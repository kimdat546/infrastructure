# M4 private machine health: read-only fixture review

**2026-12-19 ICT · Offline checkpoint only.** This exercise covers a data
contract and refusal behavior, not live connectivity or deployment. It uses
no private observations and does not consult or install an agent. Existing
receivers, services and routes are unchanged.

## Trust and scope

- Separate the **scope policy** from the **observation**. For each
  independent capacity, Dify or AdGuard slot, check the source/subject
  pair pinned by the policy and the allowed record kind. Scope for one
  slot does not grant access to another. A sample cannot extend its scope
  or authorize another read. This is matching, not live authentication.
- Send only normalized evidence into the Rust evaluator. It compares scope,
  completeness, timestamp and allowed fields without executing content or
  looking up a missing record. The fixture CLI emits a projection, not a
  transport, a control interface or a job recommendation. It emits no source
  or subject IDs, real topology, addresses, secrets, URLs or raw logs.
- Force an evidence-only path. No general discovery, network/service probes,
  shell, container/socket/admin access, host or privileged mounts, route
  grants, access to service data stores or credentials, writes or execution.
  Do not use Dify or AdGuard as health test targets or infer either service's
  condition from the host, a different service, or a prior sample. Do not
  change their configuration, data, workloads or availability controls.

## Fixture evidence contract

The CLI reports a synthetic fixture envelope
`infra-private-health-fixture-v1` with `source: synthetic_fixture` and fixed
cases. Each case separates `capacity`, `dify` and `adguard`.

- Capacity uses CPU utilization `cpu_bp` (0–10000 basis points), memory
  `memory_bytes` and root storage `root_bytes` (each `[total, available]`,
  in bytes). Missing counters remain null, not zero. Require a valid,
  in-scope and fresh observation with at least one valid counter; impossible
  ranges or pairs fail closed. A real zero in a valid counter is evidence,
  but capacity is never authorization to schedule a job.
- Require each service's own explicit, typed observation for
  `healthy` or `unhealthy`. Capacity cannot set service health. Explicit
  `unavailable` is accepted only as a typed normalized status in fresh,
  scoped evidence; it is not `unhealthy`. Authentication or transport
  denial is Unknown, not evidence of service unavailability. Missing,
  denied, mismatched, stale or malformed evidence must not produce a
  numeric capacity value or a green health indicator.
- The synthetic freshness limit is 300 seconds, inclusive, against the
  fixture clock. This does not change the existing Machines freshness rule
  or sender/receiver TTL. Reject future evidence and duplicate records for
  the relevant subject instead of guessing which record to use. An unknown
  case has a categorical reason, not a copied error or a live recheck.

| Local acceptance case | Required result |
|---|---|
| Fresh, scoped capacity and independent service observations | Keep each observation distinct; preserve a measured zero, and show a service healthy only from its own explicit evidence. |
| One counter omitted; all counters omitted; invalid count or pair | Preserve null for omitted counters; all missing or malformed evidence is unknown, never synthesized. |
| No record, wrong source/subject, duplicates, future or expired observation | Unknown with a categorical reason; do not use stale, cross-subject or fallback data. |
| Explicit unavailable evidence; one service healthy and the other absent | Distinguish unavailable from unhealthy; do not borrow health. |
| Output allowlist | Only typed synthetic results; no raw input mode, payload, identifiers, credentials or infrastructure side effect. |

## Reproduce offline

Use the reviewed checkout with existing cached Rust dependencies. These
commands only test and print synthetic fixture data; none contacts a service.

```sh
cargo test --locked --offline -p infra-core private_health
cargo test --locked --offline -p infra-finops-json --test private_health_cli
cargo run --locked --offline -q -p infra-finops-json --bin infra -- machines health --fixture
cargo fmt --all -- --check
```

Fixture checks do not certify multi-host collection, live authentication,
availability or a dashboard integration. Record the actual test result
separately from the acceptance cases above.

## Later approval gates (not authorization)

A real connection would first require a separate owner decision for the exact
source, subject, allowed fields, authenticated read-only transport, recipient,
freshness/rate/retention limits, cost and evidence redaction. Prove consent,
provenance, refusal/expiry, isolation and withdrawal of the new read capability
in a narrowly approved pilot before broadening it. On authorization or scope
drift, keep evidence Unknown; stop rather than widen access or change services.
Any install, grant, network/Tailscale/firewall change, live probe or deployment
requires its own scope and approval. No actual topology is specified here.
This checkpoint does not reopen M2 or M3 gates or the separate seven-day trial.
