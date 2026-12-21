# P7: infrastructure telemetry recovery drill

**Implemented offline; live recovery remains unknown.** The operator role is
`infrastructure_operator` in this model; this is not an account assignment.
No D1 export, private receipt, live sample, notification, scheduler, charge or
retention policy is involved. Do not feed real data to this harness.

## Reproduce and read

Use sh + Python 3.11+ built with SQLite 3.37+ including JSON, STRICT tables
and the sqlite3 serialize/deserialize APIs. No Python or SQLite dependency is
added to the runtime CLI. Do not install dependencies as part of the drill.

```sh
# SQLite exercise: emits only a small synthetic receipt; no DB filename accepted.
sh scripts/telemetry_drill_fixture.sh
# Rust read-only review: fixed clock, committed synthetic receipt, no DB I/O.
cargo run --locked --offline -q -p infra-finops-json --bin infra -- telemetry recovery --fixture
# Review what the exercise just produced; run this pipeline with pipefail in Bash.
set -o pipefail
sh scripts/telemetry_drill_fixture.sh | cargo run --locked --offline -q -p infra-finops-json --bin infra -- telemetry recovery --fixture-stdin
# Controlled negative: a changed image must report hold (exit 2).
sh scripts/telemetry_drill_fixture.sh changed | cargo run --locked --offline -q -p infra-finops-json --bin infra -- telemetry recovery --fixture-stdin
```

The exercise uses all five current bootstrap DDLs in `apps/telemetry`: latest
status, metrics history, audit, its index and retention metadata. It creates
three synthetic hosts, copies a committed SQLite database using the online
backup API, closes the source, serializes and closes the backup connection,
then restores the independent image into a distinct, empty private memory DB.
No path, URI, attached database or caller SQL is accepted. The copy exists
only for this process: it is not an off-host, durable or encrypted backup.

The verifier checks the image SHA-256 against the digest taken at capture
(not a signature); SQLite integrity/foreign keys; the full catalog against
the source and expected object names; all columns/rows of all four tables;
and a post-restore query for all three hosts, including counts, CPU and
watermarks with a separately known fixture answer. Raw rows, traces, hashes
of private data and database images are not reported. Isolation, corruption,
logical data changes and missing indexes are distinct from a successful read.

## Interpretation

Only the compiled receipt, or its exact JSON value on stdin, can return
`fixture_pass` (exit 0). Stdin is bounded to 4 KiB; it is never attested.
Even an exact replay does not prove a new run. Noncanonical otherwise-clean
input and incomplete, future, stale or mismatched evidence return `hold`
(exit 2). Output carries only an allowlist of fields and local alert codes.
There is no wall-clock monitor or notification. Times are **scenario UTC
seconds**, not today's observations or host performance measurements.

| Example bound (not policy) | Meaning in this scenario |
|---|---|
| 300 s source/intake age | Use the oldest latest observation across the exact three-node roster; a missing member produces unknown. Check the age of the receipt separately. |
| Backup 3,600 s; drill 86,400 s | Flag late/missing backup and drill independently, reject impossible chronology. No timers are created. |
| Copy retention 604,800 s | Modeled maximum usable age; no promise the copy was stored this long, and no pruning. |
| RPO 300 s | Simulated incident (start) minus oldest recovered latest timestamp. Must match the source watermark at backup. |
| RTO 60 s | Scenario end minus start, including restore and verification; not a production benchmark. |
| Capacity | Simulated free bytes must fit a full image and a restore destination (2 × measured image bytes); no host disk inspection or future growth guarantee. |

Exact bounds pass; one second or byte beyond the applicable bound holds.
A local alert can reflect missing evidence rather than an observed outage.
The reproducible positive scenario yields a 36,864-byte image, modeled loss
window 60 s and modeled recovery 5 s. The image is synthetic, not a measure of
live volume. Real backup custody, encryption, retention selection, target
isolation, measured live RPO/RTO, storage headroom and alert delivery remain
unverified and require a separately scoped design. No change to M6 cadence.

```sh
cargo fmt --all --check
cargo test --locked --offline -p infra-finops-json telemetry_recovery
cargo test --locked --offline -p infra-finops-json --test telemetry_recovery_cli
cargo clippy --locked --offline -p infra-finops-json --all-targets -- -D warnings
```
