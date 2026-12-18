# Active session handoff — Infrastructure
**2026-12-18 ICT.** Read this first, then [AGENTS.md](AGENTS.md), [ROADMAP.md](ROADMAP.md), [PROJECT_STATE.md](PROJECT_STATE.md).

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
Static lock review did not establish advisory or installed-file status. Real
comparison, private staging and deployment require separate owner approval;
the seven-day trial is not part of this work.

### Next checkpoint · bridge/live comparison review only

1. **Review the contract before implementation.** Source: the existing Rust collector's narrow `verified_monthly_summary` DTO, not raw billing rows. Proposed destination: the opt-in FinOps view on the existing authenticated `GET /api/v1/dashboard` bridge, not a new public endpoint. Keep plain inventory v6 and legacy detail totals unchanged. Draw the owner, personal GitHub login and expected UTC billing month from private, independent server configuration and verified Access context, not the request header, client or provider payload. Limit the display lease to the verified session expiry (at most 15 minutes).
2. **Require a fixture-only acceptance plan first.** Verify server-side rejection before sending billing bytes for wrong owner, missing binding or wrong month, and for expired sessions. The response must be private/no-store; never put the report in static bundles, browser storage, URLs, logs or public artifacts. Use only synthetic records to verify the optional view, the legacy inventory response, the fresh/stale timestamp label, a genuine zero versus Unknown, minute versus gigabyte-hour quantities, and that denied or invalid evidence never falls back to demo or detail totals.
3. **Separate authorization for any real read.** If fixture and privacy review pass, ask the owner to approve one bounded, read-only personal usage summary GET for the exact account and UTC month on a trusted owner workstation. Use scoped credentials, one attempt, a 10-second deadline and a 1 MiB body cap, with no retries or permission escalation. Compare the account, month, summary source, collection time, grouping and units, and the provider's separate gross, discounts and reported net against the narrow projection. Stop on denial, scope mismatch, stale/invalid/partial evidence or an ambiguous result; inspect the raw response only transiently and in private; report only sanitized status. Do not write to Git, D1, other storage or a production API as part of the comparison.
4. **Decision and rollback gate.** A passing read is evidence only. Seek separate acceptance for any bridge code/config or deployment, including rollback to the existing inventory-only response with no optional summary. If the evidence or scope fails, hold at Unknown without production changes. Never use this path to rerun, backfill, extend or replace the seven-day trial.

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
- Active branch `phase-2/cloudflare-billing`, draft [PR #1](https://github.com/kimdat546/infrastructure/pull/1). Verify its current head. The repository is temporarily public, so keep private observations and credentials out of Git and builds.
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
