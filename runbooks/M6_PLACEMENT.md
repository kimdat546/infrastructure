# M6 placement: when is a day covered?

Use one independent UTC Unix-seconds reference for a reproducible offline review:

1. `infra placement query --as-of T` **prints** a read-only query with the numeric cutoff embedded. It does not connect to D1. Use its aggregate results only from a separately authorized collection. This review requires no collection.
2. `infra placement report --metrics FILE --as-of T` classifies those results as of **T**, not necessarily today. Without the flag either command uses its own current UTC time. The report checks the embedded query cutoff against its reference instead of trusting the file's time as “now”. For a current decision use an independently current clock, not an old file's cutoff.
3. Read `provisional` and each node's `coverage_reason`. The canonical telemetry IDs in [inventory](../inventory/servers.json) and the [D1 schema](../apps/telemetry/history.sql) are `mac`, `thinkpad-e480` and `vps`. Never infer a fourth machine or substitute a similarly named project/alias. Unexpected node names or duplicate aggregate rows are rejected. No caller-provided roster is accepted.

For query cutoff A, the interval is exactly **(A − 86,400, A]**. Each of the 288 right-closed 300-second slots must contain at least one distinct timestamp for that node; the total count must equal the distinct timestamp count. Consecutive samples must be no more than 420 seconds apart (nominal 300s with up to 60s jitter on either side). Samples exactly at the open left edge are excluded; a sample at A is included. The first and final slots bound the edges. This measures time-slot coverage, not first-to-last distance: 288 exact five-minute ticks span 23h55m but cover all 288 slots. If jitter crosses a slot boundary and leaves a slot empty, stay provisional. No interpolation or filling gaps.

The query must not be from the future or more than 300s older than the report reference. Each node's latest sample must also be within 300s of the report reference. All nodes must share one query cutoff. Data older than the window cannot affect pressure; a stored timestamp after A invalidates that node rather than being silently used or ignored. A deliberately historical query over a database with newer observations therefore does not qualify. A node with zero rows, a missing node, any unverified window, duplicates or gaps keeps the fleet provisional and withholds local placement targets. Historical aggregate JSON remains readable; CPU limits and unknowns are preserved but old counts and extrema cannot prove coverage. The aggregator trusts the supplied export as evidence, not as authenticated provenance. Temporal coverage is not proof that every metric exists, that costs are known, or that deployment is authorized.

## Pressure and recommendations are separate from time coverage

`provisional` retains its fleet/time meaning. A node may have all 288 time slots but only report uptime. A positive local target also requires `cpu_ram_evidence: sufficient` on **that** node: at least one sample in every slot must jointly contain CPU (0–100%) and a valid RAM pair (total > 0, 0 ≤ available ≤ total). The aggregate must include the new precision fields. Missing core evidence gives unknown pressure rather than low when no actual warning is present. An observed warning such as CPU throttling is not erased by other missing metrics. PSI, swap, temperature and OS-specific signals can warn when available; they do not replace CPU/RAM and are not mandatory if unsupported. There is no GPU requirement in these workload rules.

The ThinkPad rule uses the **minimum available bytes ≥ 2,147,483,648**, not the rounded GiB shown in `min_available_memory_gb` (a historical field name). Missing exact headroom blocks the target. Pressure likewise uses unrounded CPU/PSI/temperature, original disk bytes at decimal 20/50 GB, exact 70/85% RAM thresholds and contemporaneous swap bytes (≥25% of the same sample's total or ≥256 MiB). Legacy rounded exports can still show integral Mac warnings but cannot approve new placement. Mac high pressure means reduce local load; deferring work is the fallback unless the caller supplied `--github-public` for standard public CI. That option is not an invoice or authorization to dispatch.

## Machine evidence v1 (local JSON)

`infra placement export --stdin [--as-of UNIX]` consumes the **same aggregate** as
`placement report` via stdin (bare row array or successful Wrangler result array;
64 KiB maximum). It does not query a database, read a path or collect telemetry.
Try the public [synthetic example output](../fixtures/placement/machine-evidence-v1.example.json):

```sh
jq '.metrics.rows' fixtures/placement/minevo-audit.json |
  cargo run --locked --offline -q -p infra-finops-json --bin infra -- \
    placement export --stdin --as-of 1800000000
cargo test --locked --offline -p infra-finops-json --test placement_query
```

- Read `kind=infra.placement.machine_evidence` and `version=1` before consuming fields.
  Exit 0/`reported` means the aggregate could be described, **not** that coverage or
  resources suffice. Exit 2/`refused` returns a fixed reason and no machines for
  bad arguments, invalid/over-limit JSON, duplicate member names, failed results,
  duplicate/unknown IDs or an empty export. After `placement export` is recognized,
  even non-UTF-8 arguments receive the export refusal with both authority flags
  false. Do not send private data.
- All `*_utc_s` fields are integer Unix seconds UTC. `evaluated_at_utc_s` comes
  from the local clock (`system_utc`) or an explicit historical reference
  (`replay`), never from a row. `query_cutoff_utc_s` is the common query cutoff
  or null. `latest_in_window_utc_s` is the last reported timestamp inside that
  machine's query window, **not** a host heartbeat or the time of the last CPU
  measurement. The query cannot recover timestamps outside its window.
- Machines appear in fixed inventory order, **not** ranked. Check fleet
  `window.provisional`, the individual `coverage.reason`, counts and maximum gap
  (seconds), and `cpu_ram_evidence` separately. Null means unreported/invalid;
  an observed zero is not the same as missing. `cpu_avg_pct` is observed average
  CPU percent (0–100). RAM fields are observed extrema in bytes, not necessarily
  contemporaneous, not reserved headroom and not the size of a job that could
  run. Allocatable RAM is always null. `cpu_ram_slots` counts slots with joint
  valid observations, not the number of free slots.
- `window_pressure` preserves an observed M6 high/medium warning even for an
  incomplete or stale window, but never reports low or sufficient CPU/RAM on
  that evidence. `pressure_at_reference` is unknown for such a machine. On a covered window, lack of joint CPU/RAM evidence never proves low
  pressure, but an observed warning still counts. `pressure_reasons` and
  `unknown_signals` are generated by M6, not copied from caller text;
  `evidence_holds` distinguishes incomplete time coverage from missing core
  observations. A valid zero available RAM sample necessarily sets the SQL peak
  RAM band to 2. A reported zero without that band adds `zero_ram_conflicts_with_band`
  and cannot yield low pressure or sufficient evidence; independent warnings remain.
  The export does not divide minimum available RAM by a maximum total from a
  different timestamp. Optional OS signals may be unavailable even for covered rows.
- Every output is offline and unattested: caller-provided source, trust, billing
  or permission claims have no effect. `cost.status` stays unknown and
  `incremental_usd` null, never zero by default. Even a complete-looking replay
  has `reserved:false` and `execution_authorized:false`. There is no target,
  recommendation, provider call, API/MCP surface or execution path. Ranking and
  project-specific policy belong outside this evidence interface. Existing
  `placement report` and `placement assess` retain their own contracts.
