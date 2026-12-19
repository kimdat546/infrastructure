# M3 · Bounded GitHub Actions jobs (`infra job`)

Minimal real M3 dispatcher (2026-12-19). It dispatches **only** jobs reviewed in
[`policies/jobs.json`](../policies/jobs.json), watches the run to a terminal
conclusion, cancels its own run at the deadline and keeps a durable journal so
an ambiguous outcome is never re-dispatched. It is not a remote shell: there is
no free-form command, only bounded inputs of a pinned workflow.

Code: `crates/infra-finops-json/src/jobs/` (policy, journal, transport,
engine, CLI). Workflow: [`.github/workflows/m3-probe.yml`](../.github/workflows/m3-probe.yml).

## Commands

```sh
cargo build --locked -p infra-finops-json --bin infra
B=target/debug/infra

# Dispatch and watch (default). Exit 0 success, 1 failure/rejected,
# 2 refused before dispatch, 3 unresolved, 4 timed out / cancel unconfirmed.
$B job dispatch m3-probe --ref main --input sleep_seconds=5 --timeout-minutes 5

$B job list                              # journal summary
$B job status <cid> [--watch]            # reconcile by correlation id (never dispatches)
$B job cancel <cid>                      # cancel our own run, bounded wait
$B job abandon <cid> --confirm-no-run    # close an unresolved record only if no run exists
```

Common option `--journal DIR` (default `.local/m3-journal`, git-ignored, mode 0700).

Token: `INFRA_GITHUB_TOKEN`, `GH_TOKEN`, `GITHUB_TOKEN`, else `gh auth token`.
It is passed only on curl's stdin, never in argv, output or the journal. Needs
`repo`/`workflow` (classic) or Actions write on this repository (fine-grained).
No new token was created for M3; the existing `gh` login was used.

## What each dispatch checks (fail-closed)

1. **Policy, before any request:** job name in the allowlist; `--ref` exactly
   in `allowed_refs`; inputs only those declared, within bounds
   (`sleep_seconds` uint ≤ 240); the correlation input is reserved;
   timeout ≤ `max_minutes` (8).
2. **Journal:** take the exclusive lock (`lock` file, `create_new`); refuse
   while any record for the job is `intent`/`dispatched`/`running`/`unresolved`;
   corrupt, tampered or unexpected files (including an interrupted `*.tmp`)
   block everything.
3. **Preflight (GET only):** repository identity and `visibility: public`
   (standard GitHub-hosted runners are free for public repositories, so no
   paid overage is possible; private repositories are refused because their
   allowance is not verifiable here); branch → commit SHA; workflow file at
   that commit hashes to `workflow_sha256`; workflow registered and active;
   **no other run of this workflow is active** (any actor, revision or attempt).
4. **Intent** is written and fsynced, then exactly one `POST …/dispatches`
   with `{ref, inputs + correlation_id}`.
   - 2xx → `dispatched`; 4xx (except 408/429) → `rejected` (terminal, no run).
   - 5xx, 408, 429, network error or timeout → **`unresolved`, never retried**.
5. **Discovery:** the run whose `display_title` (`run-name: m3-probe <cid>`)
   contains the correlation id. Exactly one match is required (0 or ≥2 →
   `unresolved`). Provenance: `head_sha` = preflight commit, `head_branch` =
   ref, `event` = `workflow_dispatch`, `path` = workflow, `run_attempt` = 1;
   a mismatch cancels the (own) run.
6. **Watch:** poll every 10 s until `completed`; then verify the job set
   (`expected_jobs` = `probe`) and record GitHub's billable milliseconds
   (`/actions/runs/{id}/timing`). At the deadline the dispatcher cancels **its
   own run id** and waits up to 180 s for confirmation; if not confirmed the
   record stays `running` (active) and blocks new dispatches.

## Recovery

- `unresolved` (ambiguous dispatch, run not found, duplicates, interrupted
  `intent`): run `infra job status <cid>`. It searches by correlation id only;
  if the run exists it is adopted and followed, otherwise the record stays
  unresolved. After checking the Actions page yourself, `infra job abandon
  <cid> --confirm-no-run` closes it (refused if a matching run exists).
- Stale `lock` after a hard crash (SIGKILL, power loss): it is never stolen
  automatically. Confirm no `infra job` process is running (`pgrep -fl "infra job"`),
  then remove `.local/m3-journal/lock` by hand and run `status`.
- Corrupt record: do not edit; move the journal aside, inspect, and decide.
  The dispatcher refuses to run while the journal is inconsistent.

## Changing the reviewed job

Any edit to `m3-probe.yml` changes its digest: update `workflow_sha256` in
`policies/jobs.json` **and** `M3_PROBE_WORKFLOW_SHA256` in
`crates/infra-finops-json/src/inventory.rs` (`inventory validate` and a unit
test enforce both). New jobs need a new reviewed workflow, an allowlist entry,
an inventory pin and owner review under AGENTS.md.

## Registration note

GitHub only accepts `workflow_dispatch` for a workflow it has registered: a
file on the default branch, or one already triggered by another event. Before
merge, `m3-probe.yml` was registered with one temporary echo-only `push` run on
the PR branch (commit `400ab31`, run 50472185323, `permissions: {}`), and the
reviewed file was restored in the next commit (`74947ce`). After merge to
`main`, dispatch with `--ref main`. The PR branch entry was removed from
`allowed_refs` after merge (2026-12-19); only `main` is allowed, verified by
[run 50477245900](https://github.com/kimdat546/infrastructure/actions/runs/50477245900) (success, 0 billable ms). See the [remaining acceptance gates](../ROADMAP.md#m3-acceptance-checklist).

## Limits (not yet M3-complete)

- The repository is public, so Actions logs are public. The probe prints only
  the correlation id and sleep seconds; no private data may be added to it.
  Private log audience is **not met** and repository visibility must not be
  changed to make it pass.
- The journal is single-host (`.local/`); deleting it loses replay protection
  for any record still active (preflight still refuses while a run is active).
- No artifacts are produced; any future artifact needs an approved
  destination, digest, audience and expiry.
