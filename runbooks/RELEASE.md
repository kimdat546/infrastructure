# Worker releases: `infra release` (M5)

## Current releases

Production as of **2026-12-25**. Times below are ICT; the intervals are approximate.

| Worker | Production version | Source and main CI | Apply and verify | Production rollback |
|---|---|---|---|---|
| Dashboard | v17 `4b16ce4f-8e3d-4c33-8031-c7afb7a39dd3` | `69f1075d` ([PR #70](https://github.com/kimdat546/infrastructure/pull/70)); [51754357665](https://github.com/kimdat546/infrastructure/actions/runs/51754357665), 4/4 | Passed, 16:30–16:31 | [v16](PRIVATE_DASHBOARD.md#previous-069a0d73-deployment) `069a0d73-6e62-49cb-8332-6546421b5e6a` |
| Telemetry | v8 `77116b8a-f53c-496a-8223-fb2e112360bd` | `eeff8c65` ([PR #71](https://github.com/kimdat546/infrastructure/pull/71), includes INFRA-51 / [PR #69](https://github.com/kimdat546/infrastructure/pull/69)); [51784205568](https://github.com/kimdat546/infrastructure/actions/runs/51784205568), 4/4 | Passed, 19:27–19:28 | v7 `0e42207b-d46d-437d-b3b3-034873e70997` |

Telemetry staging: bootstrap created `infra-telemetry-staging` without bindings. Staging apply and verify passed; workers.dev was enabled only during probes. After the production rollout, Mac and ThinkPad sent new samples at 19:30, VPS at 19:32. See the [dashboard Access and owner checks](PRIVATE_DASHBOARD.md#current-deployment) and the [still-pending live ThinkPad expiry check](THINKPAD_PILOT.md#receiver-release-and-offer-checkpoint).

## Release history

**Previous dashboard release: v16 (2026-12-25 ICT).** Production `069a0d73-6e62-49cb-8332-6546421b5e6a` from `438373b9` ([#67](https://github.com/kimdat546/infrastructure/pull/67), [#68](https://github.com/kimdat546/infrastructure/pull/68)); apply and verify passed around 14:33–14:34 ICT. [Main CI 51746741175](https://github.com/kimdat546/infrastructure/actions/runs/51746741175): 4/4. Its rollback target was production v15 `504f9b14-f15c-4dce-80bc-f8578c7da8db`. The [v16 record](PRIVATE_DASHBOARD.md#previous-069a0d73-deployment) lists the Access readback, owner's check and four open issues at rollout.

**Previous dashboard release: v15 (2026-12-23 ICT).** MonoInfra recorded
`504f9b14-f15c-4dce-80bc-f8578c7da8db` at 100% from `acd788d8` ([#63](https://github.com/kimdat546/infrastructure/pull/63) and [#64](https://github.com/kimdat546/infrastructure/pull/64)).
Apply: 16:23:05; verify: 16:23:50 ICT. Staging: `24599855-08fd-4f14-800f-89bb4cfd184d`.
Rollback: [production v14](PRIVATE_DASHBOARD.md#previous-078f3acb-deployment),
`078f3acb-c2b3-4906-b1b2-bb3509634322`, not staging. The [v15 record](PRIVATE_DASHBOARD.md#previous-504f9b14-deployment)
distinguishes the 16:04 Access reread and signed-in functional checks from the
then-outstanding visual review and owner check.

**2026-12-20 ICT** · [Dashboard production](PRIVATE_DASHBOARD.md#previous-7d789e10-deployment) passed M5 plan, apply and verify on `4fcf1bd88d26`. Version `7d789e10` replaced `68b9b121` at 100%.

The tool runs these steps in order. Pin the commit, build reproducibly, record the SHA-256 of each module, check the account, Worker, runtime and bindings, upload a version that inherits every binding, deploy it at 100%, then run real post-checks. If the post-checks fail, the tool rolls back automatically to the previous version, which it verified at plan time.

- Code: [`crates/infra-finops-json/src/release.rs`](../crates/infra-finops-json/src/release.rs) holds the decisions and the unit tests. [`release_native.rs`](../crates/infra-finops-json/src/release_native.rs) handles curl, git, the build and the evidence files.
- Targets: [`deploy/release/targets.json`](../deploy/release/targets.json). The account is pinned by SHA-256 only. Bindings are listed by name and type only.
- Build: [`scripts/release_build.sh`](../scripts/release_build.sh) `dashboard|telemetry`. It is offline and locked. SvelteKit `version.name` is pinned to the commit, so `assets.js` is byte-reproducible. Without the pin, Kit embeds `Date.now()`.
- Evidence: JSON files under `.local/release/<target>/<unix>-<command>-<slot>-<file-sha256>.json` (gitignored, mode 0600). Do not commit them. Copy only the facts that matter (version IDs, digests, outcome) into PROJECT_STATE.md or CHANGELOG.md.

## INFRA-26: release scope and recovery journal (v2, offline change)

Only `kimdat546/infrastructure` and the four Worker targets listed below are in
scope. The binary must match the checked-in target manifest. The plan binds the
full source commit, stage, Worker, account fingerprint, target policy (including
the precise probe rules), per-module digests and the verified previous platform
version/deployment. It cannot know a candidate platform version before upload:
the candidate in the plan is the artifact, not a fabricated version or the Git
SHA. Apply rebuilds it, checks the upload, and records the provider's version
and deployment identity at the transition. Verify and rollback require the
same clean pinned checkout and target. JSON receipts carry the source/plan
hash; restored bytes and candidate bytes are distinct.

| Requested rollout | Required staging and health evidence |
|---|---|
| dashboard-staging | Uses its own scoped synthetic/no-data denial probes. Bootstrap is possible only under its existing manifest. No upstream staging or production Access inference. |
| dashboard | Pass `--staging-evidence FILE` to **plan**, pointing to a local v2 successful, non-drill dashboard-staging **apply**. Same commit, build digests and account. Both plan and apply re-verify that staging version/deployment and the staging denial policy; apply uses the exact proof embedded in its plan. Production separately checks its current active version and its own Access denials before upload, then probes the deployed candidate. Staging does not replace the owner-read or CI/Access checklist below. |
| telemetry-staging | Same bootstrap and bounded probe window as dashboard-staging, but the receiver denies all five requests with an empty body. No bindings, route, cron or drill. |
| telemetry | Provide only a local **telemetry-staging** v2 successful non-drill apply from the same commit, module digests and account. Production plan and apply each recheck the live staging deployment, bytes, binding names/types and denials. Production independently checks offer health and validates its own bindings; neither lane accepts evidence from the other. |

Use only the exact path printed by each successful command. Names are unique
even within the same second; files are create-new 0600, flushed, never
truncated. A partial write cannot validate against its filename. Old v1 files
remain untouched and readable for history but are **not accepted** as authority
to deploy, verify or restore. Do not upgrade or rehash one by hand. Start a
fresh plan using current evidence; do not substitute a recorded prior version
from another Worker or a source SHA.

### Unconfirmed closure or evidence: stop on exit 4

An attempted staging enable is ambiguous until a disable has been attempted
and an independent status read reports **both** workers.dev and previews off.
A lost enable/disable acknowledgement is not a status read. Bounded close
attempts still run after warm-up or HTTP errors. A failure to confirm closure
takes priority over a simultaneous probe error. This applies to direct verify
and nested dashboard or telemetry production plan/apply: a staging incident blocks production
before upload. A plan can save a private incident even without a source receipt.
It is not a plan or permission to run a release. No existing open endpoint is
taken over on entry; failure of the at-rest preflight still refuses the operation.

If traffic could have changed but evidence creation, writing or either sync
failed, exit 4 reports that evidence was **not durably saved**. Keep the
command, requested target, source commit, possible candidate, last requested
platform version and recorded previous identity shown locally. Unknown is not
a version. An unconfirmed window identifies the Worker to inspect (for a
production plan this may be its **paired staging Worker**, not production). Stop all
publishers. Have the owner inspect the actual deployment/version and confirm
both window flags; do not rerun apply, infer traffic from a submitted request,
or use an incomplete file for rollback. Use only an intact, verified recovery
record matching that exact active deployment. If none exists, recovery requires
separate owner review, not a guessed publish. No provider CAS is available.

Only the exact dashboard and telemetry production pairs enter plan/apply. All other production lanes remain on HOLD. A missing or cross-lane staging record is refused before credential discovery or building. Verify/rollback still require their own valid, scoped records.

Both automatic and manual recovery compare the live **deployment ID and version
at 100%** with the recorded candidate before writing. This detects a newer version,
split traffic, and a separate rollout of the same version. The recovery target
is the recorded previous platform version; its ID, number, bytes, bindings and
runtime are rechecked before restoring. After the write, verify the returned
deployment, module bytes and target-specific probes. Failure or an ambiguous
publication is not success or proof nothing happened: keep the private record,
stop and inspect; no automatic retry of an uncertain write.

**Concurrency and trust limit:** one operator-controlled checkout, local
filesystem and exclusive publisher per Worker. The OS lock serializes M5
processes sharing that checkout. No provider atomic compare-and-swap is
established: a different publisher could race **between** the final read
and write. Do not use this lane if another machine, CI job or dashboard
user can release concurrently. No ACL, provider or production acceptance was
changed in this patch. Digests detect mismatch, not forgery by the local owner;
the journal is not backup storage. Replacing the checkout, changing its code
or writing its private journal is outside that trust boundary. The independent
postchecks do not prove a signed-in owner session.

Offline QA only (from the repo, cached toolchain/dependencies):
```sh
cargo fmt --all --check
cargo test --locked --offline -p infra-finops-json release
cargo clippy --locked --offline -p infra-finops-json --all-targets -- -D warnings
```
Tests use fake API/probes; the journal collision test creates only synthetic
mode-private evidence under the repository's ignored `.local/`. No release CLI
invocation, HTTP, credential, published version or live health is part of QA.

## Safety rules (enforced by code)

| Rule | Where |
|---|---|
| `HEAD` must equal `--commit` (full SHA) and the tree must be clean. | `pin` |
| `INFRA_CF_ACCOUNT_ID` must hash to the target's `account_sha256`. The credential must be able to read that account's Workers. | `preflight` |
| The script must be `infra-*`. A production target cannot bootstrap or drill. A target that bootstraps cannot require bindings. | `parse_targets` |
| The live version must be alone at 100%, with the target's compatibility date and flags. Every required binding must be present with its type, and nothing may exist outside required + optional. | `plan`, `check_bindings` |
| workers.dev and previews must be off at rest. A production target probes only its own custom domain. | `at_rest`, `open_window` |
| The current version must pass the post-checks during `plan`, or it is not a verified rollback target and the plan is refused. | `plan` |
| `apply` rebuilds the artifacts and requires them to reproduce the planned digests. It refuses if the active version or bindings changed since the plan. | `apply` |
| The upload sends every live binding as `{"type":"inherit"}`. No secret value is read, sent or re-entered. | `apply` |
| The tool verifies that the candidate is alone at 100%, that its bindings and runtime match the previous version, that the live module bytes are identical to the build, and that the HTTP checks pass: one passing round after the settle wait, then N confirmation rounds. | `verify_version`, `run_checks` |
| On failure, the tool deploys the previous version once and verifies it the same way (traffic, digests, bindings, HTTP). It does not retry automatically. | `apply` |
| Production targets require `--allow-production`, which records separate owner authorization (M5 item 3). | `preflight`, `rollback` |
| The token is used only on curl's stdin (`-K -`). It never goes in argv, a child's environment, logs, errors or evidence. Errors carry HTTP status and Cloudflare error codes only, never response bodies. | `release_native.rs` |

## Usage

```sh
export PATH=~/.nvm/versions/node/v24.24.0/bin:$PATH   # Node 24 + apps/dashboard `npm ci` done
export INFRA_CF_ACCOUNT_ID=<32-hex account id>          # not committed; hash is in targets.json
# Credential: CLOUDFLARE_API_TOKEN if set, else the owner's `wrangler login` (wrangler auth token).
git checkout <commit> && git status --short              # must be clean
cargo build --locked -p infra-finops-json --bin infra
./target/debug/infra release plan  --target dashboard-staging --commit "$(git rev-parse HEAD)"
./target/debug/infra release apply --plan .local/release/dashboard-staging/<printed-plan-file>
./target/debug/infra release verify   --evidence .local/release/dashboard-staging/<printed-apply-file>
./target/debug/infra release rollback --evidence .local/release/dashboard-staging/<printed-apply-file>
```

Exit codes: 0 = ok. 1 = refused or error, nothing changed if it happened before the upload. 3 = post-check failed and the rollback was verified. 4 = a recovery, publication, probe-window closure or required evidence write is unconfirmed, or there was no rollback target. **Exit 4 needs a person now.**

`rollback` restores only the `previous.version_id` recorded and verified in an apply evidence file. A Git SHA is never used as a version to restore. The tool records which version it superseded.

## Targets

| Target | Kind | Worker | Probes | Bindings (names/types) |
|---|---|---|---|---|
| `dashboard-staging` | staging | `infra-dashboard-staging` | workers.dev, on only while probing | none (required and optional both empty) |
| `dashboard` | production | `infra-dashboard` | `https://infra.hypercoding.dev`: 302 to the Access login on 7 paths, plus a bogus `CF_Authorization` cookie, a bogus `Cf-Access-Jwt-Assertion` header and a POST | required D1 `MACHINES`, secret `AUDIENCE` `ISSUER` `OWNER` `STORAGE`; optional D1 `HISTORY`, secret `CF_READ_TOKEN` `GH_READ_TOKEN` |
| `telemetry-staging` | staging | `infra-telemetry-staging` | workers.dev only while probing: five empty 403 responses, each with `Cache-Control: no-store` | none (required and optional both empty) |
| `telemetry` | production | `infra-telemetry` | `https://telemetry.hypercoding.dev`: health `GET /v1/stable/thinkpad-e480` returns 200 or 204 with no-store; `/` and `GET /v1/samples` return 403; a malformed sample POST returns 400 | required D1 `MACHINES`; optional secret `VPS_KEY` `THINKPAD_KEY` `MAC_KEY` `THINKPAD_RELEASE` |

Production bindings were documented in the runbooks on 2026-12-19. Each production plan checks them against the target and fails closed on differences. Review any changes in Git before release.

### Dashboard production checks

On 2026-12-20 ICT Mono [confirmed the application setting](PRIVATE_DASHBOARD.md#dashboard-read-session) by read-only GET and rechecked it at 00:52 ICT. The value of `session_duration` was `730h` (2,628,000 seconds). The release check used an existing session. A passing plan checks anonymous Access redirects but cannot confirm the application's duration, policy or owner login.

After owner integration, require green CI on the exact merged commit and complete the [Access checklist](PRIVATE_DASHBOARD.md#access-configuration-checklist). Stop on unresolved duration, any other drift or missing checks. Only with separate release authorization, use a clean checkout on the Mac and existing Wrangler OAuth. Run a new production plan for `dashboard`, review the rollback version, runtime, inherited bindings and digests, then apply that plan and verify the resulting evidence. Never reuse the pre-merge plan. Check a fresh signed-in read separately. Preserve automatic rollback and follow [seven-day recovery](PRIVATE_DASHBOARD.md#rollback-to-the-seven-day-worker) if needed.

### Why staging uses denial probes

The dashboard Worker rejects every origin other than `https://infra.hypercoding.dev`. It returns `403 {"error":"request_denied"}` with `private, no-store` before it checks Access or reads data. On workers.dev, the staging copy therefore serves only that denial. It has no bindings, secrets or data, so there is nothing to expose. A matching denial body, the no-store header and the live digests prove that the exact build is running. Staging cannot show Access 302 or an authenticated owner read, because there is no Access app on workers.dev. Those checks are production-only (see below).

For telemetry, the receiver rejects non-production origins before reading a binding. On its workers.dev host, GET `/`, GET `/v1/stable/thinkpad-e480`, GET `/v1/samples`, POST a malformed sample to `/v1/samples` and POST `/v1/audit` must all return **403, zero body bytes, no-store**. The stage boots with no binding, D1, secret, route or cron; workers.dev and previews must be confirmed off afterwards. To bootstrap, plan and apply the exact commit to `telemetry-staging` using the dashboard staging procedure above. For a separately authorized production plan, use `--target telemetry --staging-evidence <printed-telemetry-staging-apply-file> --allow-production`.

This proves only that the reviewed receiver bytes can run and deny off-origin requests. CI covers the signed/D1 paths and offer logic; the production probes separately check the offer HTTP status/cache and rejected requests. Staging does **not** attest D1, signatures, or the production offer. For the staging bootstrap and production rollout, see [Current releases](#current-releases).

### Staging drill

`--drill broken-candidate` is allowed only on a target with `drill_allowed` (staging). It replaces the single `request_denied` marker in `worker.js` with `release_drill_broken`. That produces a real, deployable candidate whose body check fails, which must trigger the automatic rollback. The plan records the drilled digests, so `apply` reproduces them.

Telemetry staging has `drill_allowed=false`: its refusal has an empty body and the bundle has no dashboard `request_denied` marker. No unrelated literal or source change is used to manufacture a drill.

## Staging evidence

The first full live cycle ran on 2026-12-19 (tool commit `a1e04ae`). The steps were: plan, release, drill with automatic rollback, verify, manual rollback, verify. All passed, and workers.dev was verified closed afterwards. See [PROJECT_STATE.md](../PROJECT_STATE.md#releases). Staging-only behaviour: after enabling workers.dev the tool waits for 3 consecutive non-404 answers (warm-up, at most about 2 minutes). Then it runs the checks. It closes the window on every path, re-sending the close and re-reading up to 5 times.

## Pending owner steps [chờ chủ]

- **Authenticated owner read** after each future production release. The owner completed the [version 14 signed-in checks](PRIVATE_DASHBOARD.md#previous-078f3acb-deployment). Never ask for a cookie or code.
- **Optional GitHub Actions workflow** (`workflow_dispatch`, owner only). This needs all of the following:
  1. The owner creates the repository secret `CLOUDFLARE_DEPLOY_TOKEN`: a Cloudflare **account API token** scoped to the single infra account, with exactly **Account › Workers Scripts › Edit**. No zone, DNS, Access, D1, R2 or user permissions. Optionally add an IP filter and a TTL. The tool needs nothing else: it reads deployments, versions, content and the workers.dev subdomain, and writes versions, deployments and the script's subdomain flag, all under Workers Scripts.
  2. The repository variable `INFRA_CF_ACCOUNT_ID`.
  3. The owner approves adding the workflow file and allowlisting its SHA-256 in `crates/infra-finops-json/src/inventory.rs`. Today `inventory validate` accepts only `ci.yml` and `agent-release.yml`, so the agent did not add a workflow.
  4. The proposed shape is `on: workflow_dispatch` with inputs `target`, `commit` and `command`. Add an `if: github.actor == 'kimdat546'` guard, an environment with a required reviewer, `permissions: contents: read`, SHA-pinned actions, checkout of the exact `commit`, `npm ci`, then `infra release plan` + `apply`. Upload the evidence as a short-retention artifact (it contains no secrets). Production would still need `--allow-production`, gated by the environment reviewer.
- **Delete the staging Worker** if it is no longer wanted. Deletion counts as data deletion, so the owner decides. At rest it has workers.dev and previews off and no route, so it serves nothing.

## Limitations
- **Live digests per version** come from `GET /accounts/{id}/workers/workers/{script}/versions/{version}?include=modules`. Do **not** use `workers/scripts/{script}/content/v2?version=…`. It was observed on staging on 2026-12-19 to ignore `version` and return the most recently *uploaded* version. That made the first real rollback drill report a false digest drift, with exit 4 and no retry, as designed. For a fresh candidate it happens to return the right bytes, so it is not proof for a rollback target.

- HTTP probes cannot tell which version answered. Propagation is covered by the settle wait (10–15 s) and the confirmation rounds. The API digest check is exact.
- Stateful changes (D1 migrations) are out of scope. The tool releases code only and refuses binding changes. Migrations keep their own runbooks and need backup evidence.
- One target at a time. The historical telemetry v2 sequence is not a staging waiver. Each new production plan needs current, matching evidence from its own staging lane; old telemetry observations and dashboard receipts are not substitutes.
