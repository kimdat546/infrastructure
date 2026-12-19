# One personal GitHub Billing check via a temporary branch

**Current status (2026-12-19 ICT): blocked; the single approved run is spent.**
The owner reports [run 50371587506](https://github.com/kimdat546/infrastructure/actions/runs/50371587506)
returned `denied`. Keep the existing `ops/billing-read-once` branch unchanged.
Do not delete, update or recreate it, rerun the job, retry the read, or access
the secret. The procedure below is historical, not an instruction to run or
perform its old cleanup step. See the [current handoff](../SESSION_HANDOFF.md).

The workflow file `.github/workflows/billing-read-once.yml` was removed from review branches on 2026-12-19 so a merge cannot leave a re-runnable secret-holding workflow; its last reviewed content and the run evidence remain in git history (e.g. [`1299c4b`](https://github.com/kimdat546/infrastructure/blob/1299c4bf3368dbb12d47526db81ac728de37d5d2/.github/workflows/billing-read-once.yml)).

Historical preparation status: prepared for review on top of PR #3 head `1aa7c5f`. No branch
creation, Actions run, Billing request, secret read, provider change or
deployment was performed. This replaces the proposed workstation read,
not the separate direct private release plan in [ROADMAP](../ROADMAP.md).

## Separate decision before the owner pushes

- Review the **full immutable commit SHA** and this exact workflow. Confirm
  the intended account is the repository owner's personal account, the
  approved UTC month is **2026-12**, the existing named secret is appropriate
  for that read-only scope, and the standard hosted runner adds no cash cost.
  Do not print, inspect or change the secret here. GitHub documents
  [Plan read and the personal summary endpoint](https://docs.github.com/en/rest/billing/usage?apiVersion=2026-03-10#get-billing-usage-summary-for-a-user).
- The owner must separately approve the single real read. If authorized,
  the **owner personally** pushes the exact reviewed commit to create the
  **absent** remote branch `ops/billing-read-once`. This is a
  [push-triggered workflow](https://docs.github.com/en/actions/reference/workflows-and-actions/events-that-trigger-workflows#push),
  not `workflow_dispatch`: no default-branch merge or settings change is
  required or authorized here. Do not push a second commit to the branch
  and do not retry or use Re-run. Wait for the terminal result, then the
  owner deletes that branch. Stop if it already exists or the result is unclear.
- Only branch creation is eligible. The job checks the exact repository and
  ref, [created/deleted event flags](https://docs.github.com/en/webhooks/webhook-events-and-payloads#push),
  the first attempt, both owner actor checks and matching workflow/event SHA.
  An update, deletion or rerun cannot reach the Billing step.
  The [concurrency group](https://docs.github.com/en/actions/how-tos/write-workflows/choose-when-workflows-run/control-workflow-concurrency)
  prevents overlapping executions in the group without cancelling a running
  check. It is **not** a persistent single-use lock: deleting and recreating
  the branch could create another eligible run and is outside this approval.

## What the run checks

The hosted Ubuntu job has a three-minute limit and `contents: read`. It
checks out exactly the event revision using pinned
[checkout v6.0.2](https://github.com/actions/checkout/commit/de0fac2e4500dabe0009e67214ff5f5447ce83dd),
with credential persistence disabled, and builds the reviewed Rust CLI with
the Cargo lock. The existing `GH_BILLING_TOKEN` is injected **only into the
final check step**, not into checkout or build. Build and checkout are not
Billing requests. No cache, artifact, report write or follow-up workflow.

The exact CLI command accepts only the reviewed Actions context and month.
It sends one fixed HTTPS summary GET with a ten-second total deadline, a
five-second connection deadline, no redirects or retries, and a 1 MiB
streaming cap. It requires native curl 8.4 or newer because
[older curl versions did not enforce that cap on lengthless bodies](https://curl.se/docs/manpage.html#--max-filesize).
HTTP/1.1 is explicit, and the transport accepts only one request. The
token goes to curl's header stdin; curl does not inherit the environment
or apply a proxy or curlrc. Raw transport errors are suppressed.

The existing Rust projection validates the exact personal account and UTC
month, non-paginated coverage and provider-reported dimensions and amounts.
The single data record printed is only:

- `status`: `ok`, `denied` or `malformed`; the latter also covers a failed
  gate or unavailable transport, not just invalid JSON.
- `scope`: `personal_account` only when verified; `month`: the reviewed
  UTC period, or null if not validated.
- `sku_count`: distinct (product, SKU) pairs in the verified groups, and
  `zero_net_present`: whether a verified group has exactly zero provider
  net. Both are null when not verified; neither implies a quota balance,
  an invoice, cash paid, or all-usage zero.

No account login, price, individual SKU label, URL, provider message, raw
body, headers, token, artifacts or production persistence. Only that
sanitized record is intended for the Actions log. Treat a skipped job,
timeout, denial or malformed result as stop/Unknown; do not dispatch again.
A passing result is read-only evidence and does not authorize wiring the
production Billing source, deploying, changing Access/DNS/D1, or touching
the existing seven-day trial.

## Offline checks before any approval

```sh
cargo test --locked --offline -p infra-finops-json --test provider_adapters
cargo test --locked --offline -p infra-finops-json
cargo run --locked --offline -q -p infra-finops-json --bin infra -- finops github --summary-check-fixture
cargo fmt --all -- --check
```

The fixture command uses no credential, network or Actions environment.
The workflow and inventory digest were checked statically, and the installed
curl was checked against a synthetic local chunked body to exercise the cap.
Cargo/Rust was unavailable in the preparation environment; Rust tests,
formatter, and hosted cold-build duration remain unverified. Keep the
inventory digest fixed on any reviewed run; digest acceptance is not authority
to use it.
