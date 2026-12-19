# Worker releases: `infra release` (M5)

**2026-12-19** · The owner reports production use of `infra release`. The [dashboard record](PRIVATE_DASHBOARD.md#current-deployment) identifies version `6266af44`. Git does not establish which production version the tool released.

The tool runs these steps in order. Pin the commit, build reproducibly, record the SHA-256 of each module, check the account, Worker, runtime and bindings, upload a version that inherits every binding, deploy it at 100%, then run real post-checks. If the post-checks fail, the tool rolls back automatically to the previous version, which it verified at plan time.

- Code: [`crates/infra-finops-json/src/release.rs`](../crates/infra-finops-json/src/release.rs) holds the decisions and the unit tests. [`release_native.rs`](../crates/infra-finops-json/src/release_native.rs) handles curl, git, the build and the evidence files.
- Targets: [`deploy/release/targets.json`](../deploy/release/targets.json). The account is pinned by SHA-256 only. Bindings are listed by name and type only.
- Build: [`scripts/release_build.sh`](../scripts/release_build.sh) `dashboard|telemetry`. It is offline and locked. SvelteKit `version.name` is pinned to the commit, so `assets.js` is byte-reproducible. Without the pin, Kit embeds `Date.now()`.
- Evidence: JSON files under `.local/release/<target>/<unix>-<command>.json` (gitignored, mode 0600). Do not commit them. Copy only the facts that matter (version IDs, digests, outcome) into PROJECT_STATE.md or CHANGELOG.md.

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
./target/debug/infra release apply --plan .local/release/dashboard-staging/<ts>-plan.json
./target/debug/infra release verify   --evidence .local/release/dashboard-staging/<ts>-apply.json
./target/debug/infra release rollback --evidence .local/release/dashboard-staging/<ts>-apply.json
```

Exit codes: 0 = ok. 1 = refused or error, nothing changed if it happened before the upload. 3 = post-check failed and the rollback was verified. 4 = rollback failed, workers.dev did not close, or there was no rollback target. **Exit 4 needs a person now.**

`rollback` restores only the `previous.version_id` recorded and verified in an apply evidence file. A Git SHA is never used as a version to restore. The tool records which version it superseded.

## Targets

| Target | Kind | Worker | Probes | Bindings (names/types) |
|---|---|---|---|---|
| `dashboard-staging` | staging | `infra-dashboard-staging` | workers.dev, on only while probing | none (required and optional both empty) |
| `dashboard` | production | `infra-dashboard` | `https://infra.hypercoding.dev`: 302 to the Access login on 7 paths, plus a bogus `CF_Authorization` cookie, a bogus `Cf-Access-Jwt-Assertion` header and a POST | required D1 `MACHINES`, secret `AUDIENCE` `ISSUER` `OWNER` `STORAGE`; optional D1 `HISTORY`, secret `CF_READ_TOKEN` `GH_READ_TOKEN` |
| `telemetry` | production | `infra-telemetry` | `https://telemetry.hypercoding.dev`: health `GET /v1/stable/thinkpad-e480` returns 200 or 204 with no-store; `/` and `GET /v1/samples` return 403; a malformed sample POST returns 400 | required D1 `MACHINES`; optional secret `VPS_KEY` `THINKPAD_KEY` `MAC_KEY` `THINKPAD_RELEASE` |

Production bindings were documented in the runbooks on 2026-12-19. Each production plan checks them against the target and fails closed on differences. Review any changes in Git before release.

### Dashboard production hold

As of 2026-12-20 ICT the owner wants to keep the application's **1 month** preset. The seven-day Worker remains live. At 00:38 ICT Mono [confirmed the application setting](PRIVATE_DASHBOARD.md#dashboard-read-session) by read-only GET. The value of `session_duration` was `730h` (2,628,000 seconds). A fresh production sign-in under this setting remains untested. A passing plan checks anonymous Access redirects but cannot confirm the application's duration, policy or owner login.

After owner integration, require green CI on the exact merged commit and complete the [Access checklist](PRIVATE_DASHBOARD.md#access-configuration-checklist). Stop on unresolved duration, any other drift or missing checks. Only with separate release authorization, use a clean checkout on the Mac and existing Wrangler OAuth. Run a new production plan for `dashboard`, review the rollback version, runtime, inherited bindings and digests, then apply that plan and verify the resulting evidence. Never reuse the pre-merge plan. Check a fresh signed-in read separately. Preserve automatic rollback and follow [seven-day recovery](PRIVATE_DASHBOARD.md#rollback-to-the-seven-day-worker) if needed.

### Why staging uses denial probes

The dashboard Worker rejects every origin other than `https://infra.hypercoding.dev`. It returns `403 {"error":"request_denied"}` with `private, no-store` before it checks Access or reads data. On workers.dev, the staging copy therefore serves only that denial. It has no bindings, secrets or data, so there is nothing to expose. A matching denial body, the no-store header and the live digests prove that the exact build is running. Staging cannot show Access 302 or an authenticated owner read, because there is no Access app on workers.dev. Those checks are production-only (see below).

### Staging drill

`--drill broken-candidate` is allowed only on a target with `drill_allowed` (staging). It replaces the single `request_denied` marker in `worker.js` with `release_drill_broken`. That produces a real, deployable candidate whose body check fails, which must trigger the automatic rollback. The plan records the drilled digests, so `apply` reproduces them.

## Staging evidence

The first full live cycle ran on 2026-12-19 (tool commit `a1e04ae`). The steps were: plan, release, drill with automatic rollback, verify, manual rollback, verify. All passed, and workers.dev was verified closed afterwards. See [PROJECT_STATE.md](../PROJECT_STATE.md#releases). Staging-only behaviour: after enabling workers.dev the tool waits for 3 consecutive non-404 answers (warm-up, at most about 2 minutes). Then it runs the checks. It closes the window on every path, re-sending the close and re-reading up to 5 times.

## Pending owner steps [chờ chủ]

- **Authenticated owner read** after a production release. The agent has no Access session and must never ask for a cookie or code. The owner opens the dashboard once.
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
- One target at a time. Telemetry v2 requires deploying the receiver and the dashboard back-to-back: run two plans, then two applies.
