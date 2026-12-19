# Active session handoff — Infrastructure
**2026-12-19 ICT.** Read this first, then [AGENTS.md](AGENTS.md), [ROADMAP.md](ROADMAP.md), [PROJECT_STATE.md](PROJECT_STATE.md).

## M1–M6 at a glance

[PR #3](https://github.com/kimdat546/infrastructure/pull/3) (`review/m2-synthetic-bridge`) was verified open and unmerged at
[`65fd722`](https://github.com/kimdat546/infrastructure/commit/65fd722298c9f186b7a6bbf93a389710f0e71187), the base of this handoff. Offline acceptance is scoped to the
evidence below, not a production release or permission to act.

| Milestone | Offline evidence accepted | Next owner gate / still unverified |
|---|---|---|
| M1 · dashboard foundation | Eight synthetic UI routes; 44/44 legacy JS sources retired, no tracked legacy JS/Python; [historical migration CI](https://github.com/kimdat546/infrastructure/actions/runs/50151632442) passed at `daf782a3`. | No new M1 approval recorded. Keep migration/fixture guards; this does not certify a deployed runtime or production change. |
| M2 · private MVP | Rust fixture to signed Workerd/Wasm and private browser; v6 compatibility, owner/deny, no-store and safe Unknown checked offline. | [Single Billing run 50371587506](https://github.com/kimdat546/infrastructure/actions/runs/50371587506) returned `denied` for `2026-12`, exit 2; `scope`, `sku_count` and `zero_net_present` were null. Cause unverified. Wait for the owner to review/remediate credentials; any fresh read, runtime activation and deploy/recovery need separate approvals. Leave `ops/billing-read-once` unchanged, no retry. No-staging exception is M2 only. |
| M3 · orchestration | Bounded job review, scoped receipts and reconciliation fixture; execution disabled. | Separate scoped live preflight/connection and any access changes; then approve just one exact non-production job with verified quota, cost and durable ownership. Close with independently reviewed result and bounded recovery before any wider use. |
| M4 · private health | Scoped capacity and separate Dify/AdGuard states with fail-closed fixtures. | Approve one exact read-only check on an existing evidence path for one owner-approved machine. No direct service probes. Tailscale/firewall changes, agent installation and production rollout are separate. |
| M5 · release evidence | Exact artifact pins and candidate/reversion post-check fixtures. | Approve isolated staging, prove real health/owner-read/denial/no-store and verify recovery in its approved scope. Production and its recovery approval are separate. |
| M6 · placement | One synthetic proposal: reserves, whole-window zero cash/eligible credit, protected services and bounded recovery. | Approve measured evidence, any restore rehearsal, and one exact placement pilot separately. No verified real limits, balances, placement or restore; rollout and periodic reviews need separate approval. |

**Separate seven-day trial:** seven daily slots were approved at
[`8fb20c6`](https://github.com/kimdat546/infrastructure/commit/8fb20c647591d349268a4ca33f4db5db928f4570);
the historical checkpoint recorded the first scheduled write pending.
Current receipts, active status, executed slots and completion were not checked. Keep the schedule, existing Wasm pin and
scope unchanged; no rerun, receipt check, backfill or extension.

## M4 · machine-health offline acceptance

The owner reports PR #3 [`bb2d9a8`](https://github.com/kimdat546/infrastructure/commit/bb2d9a84109adfa9c8ca18183608021c2f72059a) applied cleanly (two commits).
On Mac, infra-core passed 57/57 and infra-finops-json 54/54 (including
`private_health_cli`); `machines health --fixture`, inventory validation and
Rust formatting also passed. This closes M4's scoped fixture checkpoint,
not live machine availability or a dashboard release.

Use the [M4 acceptance checklist](ROADMAP.md#m4-acceptance-checklist).
Any real check still needs a decision naming one machine and an existing
non-disruptive, normalized read-only evidence path and the exact scope.
Do not directly contact Dify or AdGuard, inspect telemetry credentials,
or substitute another machine, source or metric for missing evidence.
Separate approvals are required for new accounts, credentials or access,
network/Tailscale/firewall changes, installation, spend and production rollout.
Keep Unknown on missing/denied data. Continue independent offline milestones
while M4 live gates remain open. M2/M3 gates, the ops branch and the seven-day
trial are unchanged.

## M5 · offline post-check and reversion evidence

The owner reports that PR #3 [`75b4219`](https://github.com/kimdat546/infrastructure/commit/75b4219c27bf473634d68b01cbbf0b15427f9ddc) applied cleanly and was pushed.
Mac PASS: infra-core 67/67; infra-finops-json 58/58 including
`release_postcheck_cli`; `releases postcheck --fixture`, inventory
validation and Rust formatting. This closes the prior offline CLI/process
gap and accepts M5 fixture evidence, not a real release. The earlier
artifact comparison at `44520c1` remains the preceding offline baseline.

Use the [M5 acceptance checklist](ROADMAP.md#m5-acceptance-checklist).
Before any real staging, pin the candidate source, module hashes, target,
scope and budget and seek approval. Recovery needs its own approved
exercise and an independently verified platform version. Real health,
owner read, non-owner denial and no-store must be verified for both the
candidate and restored staging version. Production release and its recovery
authority require a separate decision after staging and recovery acceptance.
M2's staging exception is not applicable to M5. No enablement, provider
action or change to M2/M3/M4 gates, the ops branch or the trial occurred.

## M6 · placement evidence accepted offline

The owner reports [PR #3](https://github.com/kimdat546/infrastructure/pull/3) [`65fd722`](https://github.com/kimdat546/infrastructure/commit/65fd722298c9f186b7a6bbf93a389710f0e71187) applied cleanly and passed
on Mac: infra-core 72/72, infra-finops-json 60/60 including
`placement_evidence_cli`, `placement review --fixture`, inventory
validation and Rust formatting. This closes the local CLI/process evidence
gap. The [fixture](runbooks/M6_PLACEMENT_EVIDENCE.md) checks a single
preselected proposal and target: capacity after reserves, full-window
cost and eligible credit, protected services and scoped recovery. It is
evidence completeness only, not measured live capacity, credit, placement
or restore. Use the [M6 acceptance checklist](ROADMAP.md#m6-acceptance-checklist)
for separately scoped evidence, recovery, pilot and rollout decisions.

## M2 · live Billing check blocked (2026-12-19 ICT)

The owner reports the Billing read-once patch applied cleanly on PR #3.
Cargo tests, inventory validation and the summary-check fixture passed.
The first fmt check failed; the owner pushed [9b2f68c](https://github.com/kimdat546/infrastructure/commit/9b2f68c1e6434421e5f1956d47c88f3b32eb6e41)
(`Apply rustfmt after billing read-once check`) as a formatting follow-up.

The owner created `ops/billing-read-once` and ran [Actions run 50371587506](https://github.com/kimdat546/infrastructure/actions/runs/50371587506) once.
The Rust build completed, the credential remained masked, and the sanitized
result and exit code were:

```json
{"status":"denied","scope":null,"month":"2026-12","sku_count":null,"zero_net_present":null}
```

Exit 2. The [Rust summary check](https://github.com/kimdat546/infrastructure/blob/9b2f68c1e6434421e5f1956d47c88f3b32eb6e41/crates/infra-finops-json/src/wire.rs#L147-L151) maps HTTP 401 or 403 to this same status;
the sanitized result does not distinguish them or establish why access was
denied. **Live Billing is not accepted.** The owner handles credential
remediation; no verified Billing evidence or runtime source is available
and the private dashboard stays Unknown. Keep the existing ops branch
unchanged, overriding the older runbook cleanup instruction for this run.
No retry, rerun, branch recreation, deletion, secret access, or trial
action. Continue unrelated offline milestones. M2's staging waiver stays
in place; source activation and deploy are still separate approval decisions.

## FinOps · offline checkpoint closed

Owner-reported Mac evidence (local commits, not a production release):
- Confirmed the initial patch tree `4293975f`, then applied the inventory/format hotfix cleanly as `616d5d6`. The `infra-finops-json` Cargo test suite and offline inventory CLI passed. The initial patch had already passed all 12 adapter cases and the synthetic fixture CLI.
- On the hotfix, the formatter still reported 18 formatting locations across six Rust files. The owner applied `cargo fmt --all` in a separate format-only commit, `4f01c08`, and reported Rust tests still passing. No separate post-format formatter check was reported.
- Node decoder tests 8/8; demo preparation and Svelte check passed (0 errors). The demo and `VITE_INFRA_PRIVATE=1` builds passed; local Playwright demo 4/4 and private 5/5. These checks used synthetic/mocked evidence, not production billing or authentication.

The offline collector and dashboard candidate are accepted at this checkpoint. The deployed bridge is unchanged: it does not serve GitHub monthly billing, so the private view remains Unknown without the optional projection. No provider request, hosted CI, deployment, write, sync or change to the seven-day trial is part of this checkpoint.

### M2 · synthetic bridge acceptance in local Node

Local branch based on PR #2 head `74d0d1b`. The existing signed Access request
handler now has an optional, in-process test injection for the finite
`github_billing_view` envelope. Only exact FinOps opt-in on the same owner-only
`GET /api/v1/dashboard` with inventory v6 can wrap a valid response. The signed
assertion limits the lease; independent server-test binding determines owner,
account and UTC month. Missing or mismatched binding stays inventory-only; no
fixture, binding, config flag or provider source in the deployable entry. No
production rollout is implied.

Local Node 24: 15/15 passed (7 signed bridge tests with synthetic inventory and
mocked certs; 8 dashboard boundary tests). This exercises the production request
handler and the same strict v6 and billing decoders, not the generated Wasm,
Workerd or browser in this checkout. The Workerd suite adds a check that the
default Worker still sends plain v6 on opt-in and that the UI stays unconnected.
Run the existing local validation on the prepared Mac before accepting the
whole bridge milestone:

```sh
node --test apps/edge/worker-finops.test.ts apps/dashboard/tests/github-billing.test.ts
bash scripts/validate_edge.sh
```

The second command needs the already provisioned Rust/Wasm, locked frontend
dependencies, Miniflare and Chromium. It was not run here. No hosted CI,
provider request, app binding, write, deployment or trial change occurred.

### M2 · offline QA follow-up on PR #3

The owner reports native private origin and eight local Workerd routes passed
on Mac after preparing Miniflare 3. The QA patch based on `0d35feb` preflights
an external locked Miniflare 3 runner and builds `infra-api` offline before
the loopback. The [runner instructions](runbooks/PRIVATE_DASHBOARD.md#reproduce-locally)
show `INFRA_EDGE_QA_RUNNER` and the local commands. There is no lock generated
in this repository. macOS receiver/denial/replay tests use a signed synthetic
VPS sample and state **NOT RUN** for the Linux-native gate; Linux requires
`/proc` plus real Rust signing. The shared inventory decoder remains transport-
independent for the native Node refresh checker; no sync logic or schedule
changed. Local Node: 32 passed with one artifact-dependent Rust/Wasm test
explicitly excluded; the full edge/native/Workerd/Chromium run remains pending
on a prepared machine. No sync, credentials, deployments or provider requests.

### M2 · positive offline FinOps browser smoke

PR #3 QA head `f1b1395`: the owner reported the full local Mac edge script
exited 0 with Miniflare 3.20250718.3/workerd 1.20250718.0 (including eight
default Worker routes, telemetry fixture and sync 15/15); Rust formatting and
crate tests also passed. That run predates the positive billing browser case.

This increment adds a local smoke from real Rust `infra finops github
--fixture` stdout to signed Workerd inventory/Wasm and the private Chromium
FinOps panel. The separate in-memory harness checks exact scope and opt-in,
no-store, zero versus tiny positive net, SKU units and denial clearing. Default
Worker acceptance remains inventory-only and release artifacts are checked
for fixture markers. Node 24: 18 tests passed; source/shell syntax checks passed.
The new Rust/Workerd/Chromium smoke was not run on this host (no Rust or prepared
runner). Rerun `bash scripts/validate_edge.sh` on the prepared Mac. This is not
live acceptance; no provider requests, rollout or trial change.

### M2 · defensive review of the Mac-accepted synthetic path

The owner reported `validate_edge.sh` exit 0 at PR #3 head `04e9e72`, including
the real Rust fixture to local signed Workerd to Chromium smoke, denial clearing,
sync fixture tests 15/15 and a passing rustfmt check. This predates the
defensive review. The review now rechecks the Access expiry after all private
reads and requires HTTPS source metadata for the locked offline runner. Local
Node tests passed (19); the updated full edge suite remains to be run on Mac.
See the [defensive and dependency review](runbooks/PRIVATE_DASHBOARD.md#m2-defensive-and-dependency-review-offline).
Static lock review did not establish advisory or installed-file status. At
[1aa7c5f](https://github.com/kimdat546/infrastructure/commit/1aa7c5f75225188536d7e08c9a403ba3db741ed2)
the owner later reported Mac runner and rustfmt checks passed and
`validate_edge.sh` exited 0, including private Playwright 5/5, signed origin
and session denial, eight default Worker routes, the complete synthetic
FinOps smoke, and sync tests 15/15. This closes the offline evidence gate,
not real Billing or release acceptance. The seven-day trial is out of scope.

### Next checkpoint · bridge/live comparison review only

1. **Review the contract before implementation.** Source: the existing Rust collector's narrow `verified_monthly_summary` DTO, not raw billing rows. Proposed destination: the opt-in FinOps view on the existing authenticated `GET /api/v1/dashboard` bridge, not a new public endpoint. Keep plain inventory v6 and legacy detail totals unchanged. Draw the owner, personal GitHub login and expected UTC billing month from private, independent server configuration and verified Access context, not the request header, client or provider payload. Limit the display lease to the verified session expiry (at most 15 minutes).
2. **Require a fixture-only acceptance plan first.** Verify server-side rejection before sending billing bytes for wrong owner, missing binding or wrong month, and for expired sessions. The response must be private/no-store; never put the report in static bundles, browser storage, URLs, logs or public artifacts. Use only synthetic records to verify the optional view, the legacy inventory response, the fresh/stale timestamp label, a genuine zero versus Unknown, minute versus gigabyte-hour quantities, and that denied or invalid evidence never falls back to demo or detail totals.
3. **Real read blocked after the single approved attempt.** The
   [GitHub Actions check](runbooks/GITHUB_BILLING_BRANCH_CHECK.md) ran once
   and returned `denied`. Keep the existing ops branch and do not retry.
   Wait for owner remediation; any future bounded read requires a new explicit
   decision and does not automatically authorize a branch change or run.
4. **Decision and rollback gate.** A passing read is evidence only. Seek separate acceptance for any bridge code/config or deployment, including rollback to the existing inventory-only response with no optional summary. If the evidence or scope fails, hold at Unknown without production changes. Never use this path to rerun, backfill, extend or replace the seven-day trial.

### M2 direct private release plan (not executed)

**2026-12-19 ICT, owner decision:** no separate Private staging gate for M2.
Use the existing owner-only `infra.hypercoding.dev` dashboard, Worker
`infra-dashboard`, only after separately approving the deployment and its
recovery plan. The real Billing comparison remains a separate read-only
approval. No permission to enable a production Billing source was granted.
Other staging requirements are unchanged.

1. **Choose the immutable source before asking for release approval.** Use
   PR #3 `1aa7c5f75225188536d7e08c9a403ba3db741ed2` as the accepted offline
   evidence baseline, not as a production-ready Billing source. The regular
   Worker has no monthly Billing runtime source and shows Unknown for it.
   For a Billing-enabled M2 release, first review and separately authorize
   the runtime source/binding and bounded live comparison, then pin the full
   SHA of the reviewed candidate carrying that integration. An explicitly
   approved inventory-only release is different and does not close M2 live.
2. **Build and prove the candidate offline.** In a clean detached checkout of
   that full SHA, with the reviewed locked dependencies, prepared Miniflare 3
   runner and Chromium, use the existing [local build and validation](runbooks/PRIVATE_DASHBOARD.md#reproduce-locally).
   Run `bash scripts/validate_rust_offline.sh` and `bash scripts/validate_edge.sh`.
   The edge script builds the private SvelteKit bundle and Rust/Wasm, then
   runs `node apps/edge/bundle.ts` and `node apps/edge/build.ts` to emit
   `target/edge/{worker.js,assets.js,api.wasm}`. Keep the local signed
   auth/deny, browser, v6, smoke, formatting and fixture-exclusion results.
   Hash those three files with `shasum -a 256` and pin their digests with the
   source SHA; do not include a demo build or harness. Review advisories,
   lock provenance and compatibility for that source. The seven-day trial
   pins the approved raw v6 Wasm digest; as long as it may still be active,
   require a byte-identical `api.wasm` against that digest, not just matching v6
   schemas. Stop on mismatch or uncertainty; do not re-pin, run or change the
   trial to accommodate a release.
3. **Preflight the target and rollback before release approval.**
   Follow the [dashboard runbook](runbooks/PRIVATE_DASHBOARD.md#deployment-acceptance-and-recovery).
   Confirm the existing Worker/account, exact hostname, owner-only Access
   and issuer, current compatibility date/flags, binding names/types and
   resource identities (including HISTORY and MACHINES), without reading or
   exporting secrets. Check both the live settings and reviewed release config:
   `workers_dev: false` and `preview_urls: false`. Version URLs are independent
   of workers.dev. No new bindings or resources in this release step; stop on
   drift, unknown or incremental cash cost, enabled alternate URLs or failure to preserve
   settings. Do not change settings to make preflight pass.
   Record the active inventory-only version from `wrangler deployments status`
   and confirm it with `wrangler versions list` / `wrangler versions view`
   for the same Worker. Use the dashboard deployment history if it is not in
   the recent list. Match the version to known-good release evidence and
   raw module hashes (the runbook records Git source `b796167` and its module
   digests; reverify rather than assume it is still active). Capture the
   actual Cloudflare Worker Version ID as `ROLLBACK_VERSION`, not a Git SHA
   or deployment ID. Stop if a compatible, verified inventory-only version
   cannot be identified.
4. **Validate packaging, then upload and promote only if approved.** No
   Wrangler config or pin is tracked here. Use the already provisioned,
   reviewed executable as `WRANGLER`; verify its version and flags with
   local help. `RELEASE_CONFIG` is an explicit private config for the existing
   Worker/account, not an auto-generated project. Set main to the built
   `worker.js` and `base_dir` to the directory with the three reviewed modules.
   Use `find_additional_modules: true` with narrow module rules for `assets.js`
   (ESModule) and `api.wasm` (CompiledWasm). Preserve existing routes,
   compatibility and bindings; `--keep-vars` does not replace checking bindings.
   Keep config/output private.
   When the preflight has been authorized, the first three commands below
   retrieve version metadata; dry-run packages locally without upload. Verify
   the reviewed CLI/config can dry-run without remote access. Compare raw
   hashes and module list against step 2; reject altered or extra modules.
   Use a new, empty private `DRY_RUN_DIR` outside the module directory.

   ```sh
   "$WRANGLER" deployments status --config "$RELEASE_CONFIG" --name infra-dashboard
   "$WRANGLER" versions list --config "$RELEASE_CONFIG" --name infra-dashboard
   "$WRANGLER" versions view "$ROLLBACK_VERSION" --config "$RELEASE_CONFIG" --name infra-dashboard
   "$WRANGLER" versions upload --config "$RELEASE_CONFIG" --name infra-dashboard \
     --no-bundle --strict --keep-vars --dry-run --outdir "$DRY_RUN_DIR"
   ```

   After separate deployment approval, upload creates a version without
   routing traffic and is not a staging environment. Do not run
   `triggers deploy`, create a preview/alias or override dates, routes or
   bindings. Set `NEW_VERSION` to the Worker Version ID returned by the
   upload, confirm it against the approved source, modules and settings,
   then promote that one version to 100% on the current private dashboard.
   Stop on warnings about remote changes; do not bypass prompts or force.

   ```sh
   "$WRANGLER" versions upload --config "$RELEASE_CONFIG" --name infra-dashboard \
     --no-bundle --strict --keep-vars
   # Set NEW_VERSION from the upload and verify before promoting.
   "$WRANGLER" versions view "$NEW_VERSION" --config "$RELEASE_CONFIG" --name infra-dashboard
   "$WRANGLER" versions deploy "$NEW_VERSION@100%" --config "$RELEASE_CONFIG" --name infra-dashboard
   ```
5. **Immediately post-check.** Confirm the intended version at 100%, matching
   modules, unchanged exact route/Access and no alternate public origin.
   Anonymous and non-owner sessions must be redirected or denied without
   private content. In the owner's genuine session, open the private
   dashboard; verify `private, no-store` on protected responses, a dated
   inventory and plain v6 from `GET /api/v1/dashboard` with
   `Accept: application/vnd.infra.inventory.v6+json` and no opt-in.
   Compare v6 shape and behavior to the baseline without copying private
   data. Separately check the exact `X-Infra-View: finops-v1` opt-in.
   A denied refresh clears shown evidence. With an approved Billing source,
   also verify that session expiry clears shown Billing values without using
   browser storage or cache. Without that source, verify Billing stays
   Unknown; the positive-to-denied Billing case remains the offline fixture
   test. Never add a production fixture for the check. No credentials,
   assertions or Billing values in reports.
6. **On failure, roll back promptly under the approved recovery plan.** Stop
   the rollout; do not omit the explicit Worker Version ID. Run
   `"$WRANGLER" rollback "$ROLLBACK_VERSION" --config
   "$RELEASE_CONFIG" --name infra-dashboard`. Confirm the chosen inventory-only
   version at 100%, repeat owner/denial, no-store and v6 checks, and confirm
   FinOps no longer returns the monthly wrapper. If rollback is unavailable
   or cannot be verified, keep Access intact and escalate. Do not change DNS,
   Access, D1 data/bindings, secrets, CI, or existing schedules to recover.

See Cloudflare's [Wrangler Workers commands](https://developers.cloudflare.com/workers/wrangler/commands/workers/)
and [rollbacks](https://developers.cloudflare.com/workers/versions-and-deployments/rollbacks/),
[configuration](https://developers.cloudflare.com/workers/wrangler/configuration/),
and [Version URLs](https://developers.cloudflare.com/workers/versions-and-deployments/version-urls/).
This is a plan only. No live probes, Billing calls, remote uploads, releases,
rollback, push, merge, purchases, or seven-day trial actions were performed.

## M3 · offline acceptance checkpoint

The owner reports PR #3 `f816e699ac8aadbad85bfa0d5babd1f36d10b0d5` passed on
Mac: infra-core 50/50, infra-finops-json 52/52 including job_review_cli,
`jobs reconcile --fixture`, inventory validation and Rust formatting. The
review, receipt and reconciliation fixtures are enough to review the
offline policy. They do not demonstrate authenticated live provenance,
enforceable cost, durable ownership or bounded dispatch/cancel/recovery.

Use the [M3 acceptance checklist](ROADMAP.md#m3-acceptance-checklist). Next,
choose an exact bounded non-production candidate only if the owner wants to
advance, and ask separately about the scoped preflight, integration and
possible one-run pilot. Keep execution disabled while any gate is unresolved.
No new fixture states, code or live actions are part of this checkpoint.
M2 Billing, direct private release, the ops branch and seven-day trial are
unchanged.

## ThinkPad pilot · Cloudflare live · 2026-12-18 ICT
[Source b796167](https://github.com/kimdat546/infrastructure/commit/b796167b1f632718b09186ca26b09b922737adfe) and [runbook](runbooks/THINKPAD_PILOT.md). Owner approved the dedicated D1, exact telemetry hostname, receiver and dashboard release. Both Workers serve 100% of their respective traffic. All four retrieved module hashes matched. Seven intake checks and sixteen owner-gate redirects passed. Both tables remained empty. No device key, release offer, host install, scheduled sender, paid upgrade, ACL or apex/wildcard change. Workers and D1 aggregate estimates had headroom at preflight. Actual invoiced spend unknown.
Next, verify an ordinary-user sample on ThinkPad. Keep all credentials outside Git. Require host approval before system installation and timer activation. Register only the public device key, verify a single receipt in Machines and Activity, then review retention and traffic limits before scheduling. No AI caller attribution or remote execution.

## Mission and owner decisions
- Build a usable personal Infrastructure Control Center for AI-assisted development, build/test/deploy and cost visibility. USD 0 incremental cash target; unknown is not zero.
- Owner delegates routine development, isolated testing, reviewable commits; no repetitive small-step approvals. No paid upgrade/overage, production/DNS/ACL changes, secret disclosure or existing resource mutation outside scope.
- Owner now explicitly requires complete Rust-first + TypeScript migration and removal of old hand-authored JavaScript after replacement acceptance. Preserve independent fixtures, safety and rollback; no bulk deletion of unmatched logic. Backend/tooling Rust; frontend SvelteKit TypeScript; generated JS/third-party JS are not source violations.
- MCP/Docker runtime/orchestration development remains paused until a concrete need; offline migration/retirement work is allowed. Do not reconnect or change deployed MCP just to migrate a language. Avoid tooling for its own sake.
- Vietnamese communication; repository continuity rather than assuming automatic memory.

## Resume and evidence
- M2 evidence is on review/m2-synthetic-bridge, PR #3. Earlier phase work used `phase-2/cloudflare-billing`, draft [PR #1](https://github.com/kimdat546/infrastructure/pull/1). Verify its current head. The repository is temporarily public, so keep private observations and credentials out of Git and builds.
- [infra.hypercoding.dev](https://infra.hypercoding.dev) runs the private dashboard from [b796167](https://github.com/kimdat546/infrastructure/commit/b796167b1f632718b09186ca26b09b922737adfe) at 100% traffic. The existing Rust Wasm v6 API is byte-identical. The TypeScript bridge serves four additional owner-only GET paths. All three downloaded module hashes matched and all 16 anonymous HTTPS checks redirected to Access. The email form returned 200. Owner sign-in was confirmed on the original release. Authenticated tests for this revision used local signed fixtures.
- [Machines](https://infra.hypercoding.dev/machines/) previews local agent JSON in memory. The Rust binary supports bounded CPU, memory, disk, network and uptime samples. The static Linux x86-64 package ran in an isolated Linux environment. macOS parsing has fixture coverage only. A disposable Rust signature passed through the separate receiver to local D1. No device was connected or installed. Dedicated ingress and D1 are live with no device keys or release offer. See [machine telemetry](runbooks/MACHINE_TELEMETRY.md).
- [Activity](https://infra.hypercoding.dev/activity/) shows up to 20 agent events including issues and eight separate provider observations. Only successful provider writes appear in the latter. [FinOps](https://infra.hypercoding.dev/finops/) adds a fixed snapshot of D1 row counts and R2 operations across seven full UTC days. The private STORAGE binding is separate from the trial and must be refreshed independently. No monetary values or quota balances are inferred. Keep private observations outside Git.
- The approved external trial is limited to seven daily slots, pinned to [8fb20c6](https://github.com/kimdat546/infrastructure/commit/8fb20c647591d349268a4ca33f4db5db928f4570). After release the pinned operator validated the live Rust module and provider aggregates in read-only mode. The first-write status in that earlier checkpoint is historical; no receipt check or trial action is needed for the FinOps review.
- Earlier release passed 108 Rust tests, Clippy, fmt, Wasm checks, 21 TypeScript tests, Svelte checks, both builds, 4 demo and 4 private browser cases, local signed origin, workerd and Chromium on eight routes. An initial receiver test rejected streamed requests with no Content-Length. Bounded streaming and size checks now pass. Protected browser checks covered remote fixtures, local preview without upload and the real aggregate snapshot in an isolated runtime. No new CI workflow. See [release and recovery](runbooks/PRIVATE_DASHBOARD.md).
- Use the FinOps review plan above. Before any separately authorized remote enrollment, confirm approved private access to a pilot host, validate counters there and review separate ingress and key provisioning. Keep Docker and MCP execution paused. No paid resources or general job dispatch. Target USD 0 incremental spend.
- Migration accepted offline, all 44 legacy JS files retired. Keep native loopback and Worker acceptance distinct. The signed test fixtures are never production credentials.
- MCP is read-only. Prior token revocation remains unverified. Never use an exposed token.

## Maintenance
After each substantive session update this concise checkpoint, current evidence in PROJECT_STATE.md, append CHANGELOG.md; stable decisions only in MEMORY.md. Record actual run status, source SHA, costs as known/unknown, blockers, exact next work. Old historical documents stay accessible by immutable Git revision.

## Agent release signing · 2026-12-18 ICT
Owner selected GitHub Actions. ThinkPad one-shot sample and archive checks passed per owner. See [signing setup](runbooks/THINKPAD_PILOT.md#github-actions-signing--supersedes-offline-release-instructions). Manual main-only workflow prepared, local signature interop and rejection tests only. No hosted run, key provisioning, main merge, release, installation or promotion. Next use trusted owner CLI for initial setup. No private keys in chat.
