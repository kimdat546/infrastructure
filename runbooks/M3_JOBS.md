# M3 · Bounded development jobs

**The hosted probe is retired; hosted core-test remains paused.** Probe check and dispatch are refused locally, before GitHub credential discovery. The CLI refuses new submissions. The shared workflow job starts its condition with a literal `false &&` before runner allocation. No input can enable either task. This took effect on main with [#35](https://github.com/kimdat546/infrastructure/pull/35). A manual request can still create a public run entry with a skipped job. Do not dispatch or rerun it.

[ROADMAP](../ROADMAP.md#m3-acceptance-checklist) requires private, sanitized logs with size and retention limits. GitHub exposes [workflow logs](https://docs.github.com/en/actions/how-tos/monitor-workflows/use-workflow-run-logs) to public repository readers, including runner setup and completion. Suppressing output cannot restrict the audience. The workflow also cannot authenticate a local reservation from a caller-supplied ID. Reopening requires a reviewed change with evidence of both log protection and exclusive reservation enforcement. Keep visibility unchanged.

## Check safely

Use a trusted checkout, Rust 1.89 or newer for the CLI, the locked dependencies and the existing GitHub login. No new account or secret is needed for these checks.

```sh
cargo build --locked -p infra-finops-json --bin infra
B=target/debug/infra
"$B" job check m3-core-test --ref main
```

`check m3-core-test` only issues GETs. It reports the main SHA, CI receipt, evidence and blockers, without creating a journal. Expect exit 2 with `workflow_execution_paused` and `public_actions_logs` even after the pins match. Treat an inaccessible endpoint, incomplete inventory, stale evidence or unknown cost as a stop. Check again after owner integration and successful main CI. Do not use a cached check as authorization.

Review a feature change through its four pull-request CI jobs. Pushing to a
feature branch alone no longer produces a CI receipt. Once merged, the push to
`main` runs the same four jobs for the actual merged SHA. Only that main push,
not a green PR run, can satisfy the M3 receipt check (including the
[offline Mac comparison](M3_MAC.md#compare-a-coordinators-main-and-push-ci-offline))
or the [post-merge release checklist](RELEASE.md#dashboard-production-checks).

## Scope and cost

[Policy](../policies/jobs.json) and [Rust validation](../crates/infra-finops-json/src/jobs/policy.rs) define exactly two tasks in the [manual workflow](../.github/workflows/m3-probe.yml). Both require `execution_enabled` to be false in this revision. The existing constraints remain in place for main, attempt one, the owner, the expected SHA, a standard GitHub-hosted Ubuntu 24.04 runner, five minutes maximum and `permissions: {}`. They share a concurrency group. There is no command parameter, workspace checkout action, build cache, artifact upload, deployment or dispatcher credential on the runner.

- **m3-core-test** accepts no caller inputs. It fetches the exact public commit without credentials, extracts four Rust files, checks their pinned SHA-256 values, compiles with `rustc --edition=2024 --test lib.rs -o core-tests` and runs the unit tests with an empty environment, one thread and a 60-second test limit. It covers the core library unit tests only.
- **m3-probe** is retained only as a historical descriptor. Its workflow, digest and identity are shared with core-test: removing the YAML or policy entry would break inventory validation, the exact remote-policy preflight and historical receipt replay. Keep both pinned and disabled. The public CLI has no route to check, submit, watch or cancel a probe. Offline fake-engine tests are not a live caller.

[Preflight](../crates/infra-finops-json/src/jobs/preflight.rs) runs again under the writer lock before any submission.

1. Match authenticated owner and repository IDs, push access, public visibility and default branch. Resolve main, verify the workflow and CI digests, the active workflow ID, and the exact job and cost policies at that commit. Require a unique green main push CI for that SHA and the exact run attempt. Both the returned job count and row count must be four: exactly one each of `rust`, `dashboard` and `edge` with the sole label `ubuntu-24.04`, and `systemd-timers` with the sole label `ubuntu-26.04`. Order is immaterial; every row must be completed/success and bound to the same main SHA, run and attempt. A three-job receipt or a green PR run does not qualify.
2. Read all unfiltered workflow pages, including other refs, up to 1,000 runs. Reject pagination gaps, duplicate IDs, nonterminal runs, reruns and unknown receipts. The six completed first attempts observed at the 2026-12-20 cutover are pinned exceptions. Later runs require a reconciled local receipt.
3. [GitHub's billing rule](https://docs.github.com/en/billing/concepts/product-billing/github-actions) exempts standard hosted compute on public repositories from the monthly pool. Only the pinned public profile with no paid storage requests qualifies for a zero incremental cash reservation. Monthly allowance and invoice stay unknown. Private, larger or unreviewed workloads cannot use this rule. There is no Billing API call.
4. Also require at least 128 remaining REST core requests for polling, cancellation and reconciliation, with a valid reset window. This measures API capacity only. Re-read main, reject drift, cap preflight age at 60 seconds and recheck freshness after syncing intent. The full runner cap is reserved even for a shorter client deadline.
5. Require a verified private log audience. The public transport fails this check. Only the offline tests simulate a protected sink. No CLI flag or policy field can assert it.

## State and recovery

A designated, persistent single-writer checkout is required. Only for first provisioning after confirming no outstanding work, `infra job init` creates a private v3 journal and an independent append-only reservation index. Never initialize to recover lost state. Preserve existing v2 records and inspect them before any cutover. There is no automatic migration, alternate journal flag, replacement of missing files or operator abandon shortcut.

- The fixed, ignored paths are `.local/m3-journal` (0700) and `.local/m3-reservations` (0600). A kernel lock covers each mutation. A process exit drops that lock while the reservation survives. Each record is checksummed, synced and atomically renamed. The index binds the directory identity and every reserved ID. A missing record, partial write or replaced directory stops mutation. Preserve both paths if a check fails. Do not edit or discard the evidence.
- The journal holds at most 512 records, 256 KiB per record and 64 events per record. It stores allowlisted metadata, sanitized status and reason codes. No log archives, raw provider bodies or artifacts are collected. Preserve receipts for replay protection. Capacity exhaustion blocks new reservations. Deletion needs owner approval.
- This protects one trusted host. Independent clones do not share a lock. Losing the journal and index together or restoring an old snapshot cannot establish absence of earlier submissions. Keep dispatch disabled after loss. A distributed writer would require independent durable coordination.

Read preserved records with `infra job list` then `infra job receipt <cid>`. This checks the local reservation index and returns the last recorded state, not a new provider observation. Plain `status` on a retired probe also reads locally. An open historical reservation stays open; do not reset it.

### Core-test lifecycle once every gate passes

The submission form is `infra job dispatch m3-core-test --ref main --timeout-minutes 5`. It watches by default. With `--no-watch`, the provider timeout still applies but local deadline cancellation needs a foreground watcher. There is no background monitor.

- Intent and the reservation are durable before the only [dispatch POST](https://docs.github.com/en/rest/actions/workflows?apiVersion=2026-03-10#create-a-workflow-dispatch-event). Only a fresh numeric `workflow_run_id` from HTTP 200 can bind a run. Definitive rejection ends the record. Missing or reused receipts, interrupted intent and ambiguous responses hold the reservation across both tasks. A matching title cannot grant ownership. Without a receipt, stop for independent investigation. Never resend.
- Use `infra job list`, then `infra job status <cid>` for a single reconciliation or `infra job status <cid> --watch` to resume. Check the saved receipt, repository and head repository, workflow, owner and triggering actor, SHA, branch, event, attempt and exact title on each read. Read failures and mismatches keep the record active. A recovered receipt-bound run can be checked again without dispatch.
- If a verified run is still active at the deadline, even a single poll persists `timed_out` before another API call. Only a watcher or explicit `cancel` can send a cancellation. A provider timeout is also saved before checking evidence. API errors, a restart or a clock rollback cannot erase the flag.
- `infra job cancel <cid>` and a watch deadline recheck the credential and attempt before recording cancel intent and sending one scoped cancel. If the run has just finished, verify that result without cancelling. A 202, 409 or lost response still needs terminal confirmation. The 180-second grace deadline persists across restarts. An unconfirmed cancel blocks new work.
- A terminal run requires one matching attempt job, labels and conclusion, successful validation and task steps on success, no artifacts, and matching job-level Ubuntu timing of 0 billable ms. Re-read the run after collecting evidence. Missing evidence stays unresolved. Nonzero timing stops work for investigation.
- Read `conclusion` as GitHub's aggregate result. A skipped workflow or a missing or skipped job stays `unresolved` with `jobs_verified=false` and holds the reservation. The same applies to a reported success with a skipped required step. A direct run without a receipt also blocks history verification. Never adopt it by title.
- Check the per-record `exit` in `job list` or the result of `status`. Only verified success returns 0. Failure or rejection returns 1, refusal 2, pending or unresolved 3. A verified late success with `timed_out=true` returns 4, as does an active run with a recorded timeout or pending cancellation.

## Evidence and maintenance

On 2026-12-20 ICT [push CI 50589975783](https://github.com/kimdat546/infrastructure/actions/runs/50589975783) passed all three jobs at `9e24fcef89df0bb914ebfe2f2ea0f137faa256e6`. Both GET-only checks matched the workflow and policy pins and stopped on the pause, public logs and unavailable local journal. Six previous runs were observed. No new dispatch, rerun or journal initialization. The [local Mac test](M3_MAC.md) uses separate state and leaves these gates closed.

On 2026-12-20 ICT GitHub showed [main CI 50525773464](https://github.com/kimdat546/infrastructure/actions/runs/50525773464) green at `8fe968b` and six completed probe runs. [Probe 50477245900](https://github.com/kimdat546/infrastructure/actions/runs/50477245900) succeeded on main at `9e9670d`, attempt one, zero artifacts and 0 billable ms. [Earlier cancellation 50472288987](https://github.com/kimdat546/infrastructure/actions/runs/50472288987) was on a pre-merge branch. Neither exercised this revision.

For source changes, review the four file pins, then update the workflow digest in both policy entries and [inventory](../crates/infra-finops-json/src/inventory.rs). Run `cargo test --locked --workspace` and `infra inventory validate`. Tests verify the full job condition and input guard offline. The lifecycle tests simulate an enabled task with protected logs and a fake API. CI does not dispatch M3. After owner integration, recheck the new main SHA and CI. Live success, failure, timeout and recovery on the same reviewed task remain open until the private log and ownership requirements can be met.
