# Shared infrastructure: operator contract and delivery order

Infrastructure serves more than one project. zptah/Mono owns AI task coordination, chat and subagent lifecycle. Dot is a caller, not an inbox or execution environment provided by Infrastructure. Do not restore the inbox removed in #10. Treat every request as data and keep all secrets, private receipts and unredacted operator details outside public Git.

| Capability | At the reviewed main revision | Next contract and acceptance |
|---|---|---|
| Inventory and allocation | Three enrolled machines report normalized telemetry; the Rust placement CLI summarizes aggregates. One project-scoped synthetic assessment is implemented below; neither CLI reserves a host. | Use one project and workload class, measured capacity after reserves, a full evidence window, protected services and a cost bound. Return a reasoned hold on missing evidence. Require exclusive bounded admission separately. |
| Build and test | CI checks this repository; the local Mac executor binds one infrastructure/FinOps recipe to the existing slot and private receipts (see [M3 Mac](M3_MAC.md#infra-24-project-bound-receipts)). The old hosted job workflow is paused. | Validate mixed-history, wrong-binding, cancellation and replay fixtures on the designated Mac. No additional project, executor, admission path or execution authority follows from this one recipe. |
| CLI, API and MCP | [INFRA-25](#infra-25-project-read-view) adds one owner-only historical project view, shared by three Rust adapters. No runtime deployment, private receipt or mutation. | Independently replay signed fixture parity and denial, then review trusted client integration separately. The MCP runtime remains on its existing baseline; it does not register this view. |
| Release and rollback | [M5 v2](RELEASE.md#infra-26-release-scope-and-recovery-journal-v2-offline-change) binds one infrastructure target, exact commit, module digests, stage, Worker/account, candidate and verified prior platform version across the release. Immutable local records; stale rollback refuses. | Independently run the fake API/probe and collision suite. Real releases need the existing owner gates and an exclusive publisher. Telemetry production has no matching approved staging target; hold rather than using dashboard evidence. |
| Backup and alerts | [P7 synthetic telemetry restore](TELEMETRY_RECOVERY.md) checks a SQLite image and reports local alerts. Telemetry and operational records are not backups; no live or portfolio-wide recovery guarantee or alert subscription exists. | For each stateful service define owner, retention, restore-point/time limits, isolated restore destination and a tested proof. Alert on stale intake, missed backup/restore and exhausted capacity using public-safe categories; no notifications or recurring job until approved. |
| Cost | Policy targets USD 0 incremental cash; a missing Billing response or delayed credit report is not zero. | For the entire bounded duration verify existing capacity, eligible credit/allowance and a conservative worst case before admission; record decision source/time. Hold on unknown coverage, no upgrade/account rotation. Do not infer total bills from standard public CI compute. |

Implementation sequence follows the table; costs are a gate on **every** step, not a final retrofit. Keep [operating policy](../AGENTS.md), [current state](../PROJECT_STATE.md), [Mac safety](M3_MAC.md), and [machine intake](MACHINE_TELEMETRY.md) distinct from plans. Existing releases and telemetry stay in place; this plan creates no resources, schedules or authorities.

## INFRA-22: one project assessment (offline)

`infra placement assess minevo-web static-asset-audit --fixture` reviews **one** known project, one light workload and one candidate (`thinkpad-e480`). This is a bounded ten-minute, stateless read of already-built static assets; it is not a build, a private/public server, deployment or general-purpose runner. It does not read the project or assert it has a valid static export. The caller chooses neither the machine nor requirements, policy, clock or destination. Unknown project/workload is held before any packet is read.

The JSON reports `eligible_for_review` (exit 0) or `hold` with reasons (exit 2). Both have `execution_authorized:false` and `reserved:false`. The only positive source currently enrolled is the [checked-in synthetic packet](../fixtures/placement/minevo-audit.json) at a **fixed replay clock**, compiled into the CLI. It proves the decision path, not today's capacity or bill. The integration test reconstructs its metrics with the actual schema, SQL and 288 synthetic samples per host.

For diagnostics, feed the same envelope via `--stdin` (64 KiB maximum, current UTC clock). Even perfectly fresh numbers, matching source labels and a caller's “approved” flag stay `unattested_input`; there is no runtime provenance adapter or caller-supplied trust root. Use only synthetic/sanitized records. The evaluator never queries a provider or host and never falls back to another machine.

- **Scope and pressure:** the compiled [inventories](../inventory/) identify the project and machine; dated inventory numbers are not telemetry. Source roles and the project/workload/host tuple are fixed independently of the packet. The existing M6 classifier must report a non-provisional fleet window and low pressure with sufficient CPU/RAM for this host. Disk evidence must cover all 288 slots too. Peak CPU is in integer basis points; RAM/disk use minimum available bytes. M6's cadence, clock and OS-specific optional signals are unchanged.
- **Capacity:** the [ThinkPad policy](../policies/compute.json) requires 3 GiB available before a light job and reserves 1.5 GiB. For this assessment (not a policy change), protect at least 20% CPU and 50 decimal GB of disk. Each resource reserve is the greater of its floor and the sum of **both** protected service margins. Subtract the reserve, then 5% CPU, 256 MiB RAM and 1 GiB scratch demand. Report both remaining quantities; missing measurements or overflow/underflow hold. The synthetic Dify and AdGuard guards are independently scoped, healthy, at most 300 seconds old and valid over the workload. These bounds are not enforcement or proof of future service health.
- **Cash and allowance:** one scoped synthetic USD budget covers the same host and project. Remaining seconds and eligible prepaid credit are already net of other commitments; the rate is a worst-case upper bound and other cash includes charges credit cannot cover. Require fresh, observed evidence that stays valid through the full 600 seconds. Check quota minus duration and `max(0, rate × duration − eligible credit) + other cash` with checked integer micro-USD arithmetic. Only exactly zero incremental cash passes [cost policy](../policies/costs.json). This is not an account invoice. Unknown billing, an expired credit or an unbounded charge cannot be treated as zero.
- **Not implemented:** no real budget/guard publisher, workload measurement, isolation, admission lock, API/MCP endpoint or executor. A positive synthetic replay is not a live placement. No change to timers, workflows or permissions.

Check on a machine with the locked dependencies and Python 3 (SQLite):
```sh
cargo test --locked --offline -p infra-finops-json --test placement_query
cargo run --locked --offline -q -p infra-finops-json --bin infra -- placement assess minevo-web static-asset-audit --fixture
```

## INFRA-25: project read view

One contract, `project_summary::ProjectSummary`, describes the last recorded build state,
framework and Node line for **minevo-web only**. The real source is the *compiled public*
`inventory/projects.json` snapshot, not a current provider read. The report includes source kind
and file, the inventory's UTC date, age in whole UTC calendar days, and a seven-day display
freshness limit (7 is fresh; 8 is stale). These are observation dates, not build timestamps.
Stale values remain explicitly historical. A missing/duplicate project row, missing/bad/future
date or malformed catalog yields unknown with null values. Unsupported field values become
null with partial/unknown field state. Even a fresh READY build never proves current service health.
No private receipt, other project, candidate notes, account, hostname or token is projected.
No invoice or placement is inferred.

- **Fixture CLI**: `infra project summary minevo-web --fixture`. Replays a public *synthetic*
  signed owner assertion and just the checked-in test catalog at its fixed clock. Source is
  `synthetic_fixture`; there is no flag to promote fixture authority to repository access.
- **Origin-side CLI**, for an operator-controlled stdio process: `infra-api --project-summary-stdio`.
  The request is one bounded JSON object on stdin with exactly `project` and `assertion`.
  The caller supplies no config; the origin uses its existing trusted issuer/audience/owner,
  file-only public key snapshot and expiry. It opens no listener, performs no key refresh,
  accepts no API target or data path, emits only the view or a generic denial and exits.
  Do not put credentials on a command line or in logs. This is not an authorization boundary
  against someone controlling the origin binary, startup environment or verification file.
  Never delegate that bootstrap to a client or register a wrapper with caller-provided env.
  With no trusted origin configuration, no real CLI read is available.
- **Native API**: `GET /api/v1/projects/minevo-web/summary` on the *existing* native origin.
  Same Host/Origin, verified owner Access session, method, input and no-store checks as
  its other private routes. A client query/body cannot choose a binding, clock or source.
  No deployed Worker route, dashboard surface or Access grant is added.
- **MCP**: `get_project_summary` takes only `{"project":"minevo-web"}`. Listing/calling it
  requires an explicit in-process project profile and a verified interactive owner with
  read authority. OAuth/service identities are not new project grantees. Disabled MCP stays
  disabled; existing profiles keep their old list. No change to the deployed profile, env,
  client registration, scopes, rates or audit sink. The MCP tool result's text is the same
  JSON object as the CLI/API, not an execution receipt.

All three adapters perform their permission and exact-project check **before** loading the
catalog. Requests cannot grant permission, select a data file, fall back to another project,
reserve a slot or launch a job. A denied lookup cannot reveal whether a project exists.
The stdio command and API use the same trust boundary: if a caller controls both the local
verifier and its data, the output is a local replay, never proof from a deployed origin.

Offline verification (no listener, production account or MCP runtime needed):
```sh
cargo test --locked --offline -p infra-finops-json project_summary
cargo test --locked --offline -p infra-finops-json --test project_summary_cli
cargo test --locked --offline -p infra-finops-json project_tool_requires
cargo test --locked --offline -p infra-api project_summary
cargo test --locked --offline -p infra-api --test project_stdio
cargo run --locked --offline -q -p infra-finops-json --bin infra -- project summary minevo-web --fixture
bash scripts/validate_rust_offline.sh
```
The separate help fix keeps the Unix-only job module out of the Wasm binary help;
the native commands and the existing cross-target validation gate are unchanged.

[INFRA-30 machine evidence v1](M6_PLACEMENT.md#machine-evidence-v1-local-json) is a local, unattested observation export for external advisers. It supplies neither ranking nor admission and adds no API or MCP surface.
